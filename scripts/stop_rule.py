#!/usr/bin/env python3
"""When does more thinking change the move, and by how much?

The time manager decides after every iteration whether to start another one.
This script measures what that decision is worth and which signals predict it.

  stop_rule.py positions OUT --records data/*.bin [--count N]
  stop_rule.py collect POSITIONS OUT --engine TUNE_BUILD [--threads 2] [--part 0/2]
  stop_rule.py judge COLLECTED OUT --engine OTHER_BUILD [--judge NODES]
  stop_rule.py fit OUT ...

positions  draws one position a game from our own self-play records.
collect    plays one move pair from each position, so that the hash table and
           the last score are those of a game, then searches far past the
           usual time with every iteration logged (option tm_log of the tune
           build). Every move held on the way is then judged by a search of
           the position after it, with empty tables and equal nodes.
judge      has another of our builds, or more nodes, judge the same moves again.
fit        turns the judge's scores into winning chance and compares rules at
           equal average nodes: none, today's, fitted ones, and two oracles
           (one knows the long search's move; one the scores of the judge, or
           of the second judge given with --second: without it, it picks its
           own noise as well).
"""
import argparse
import json
import math
import os
import queue
import subprocess
import threading

START, REPLY, LONG, JUDGE = 100_000, 50_000, 1_600_000, 800_000
# Moves held before this many nodes are not judged.
FROM = 15_000


# ----- Positions -----

def positions(args):
    import numpy as np
    record = np.dtype([("occ", "<u8"), ("pc", "u1", 16), ("score", "<i2"), ("res", "u1"),
                       ("flags", "u1"), ("wk", "u1"), ("bk", "u1"), ("ply", "<u2")])
    rng = np.random.default_rng(args.seed)
    out = []
    for path in args.records:
        d = np.fromfile(path, dtype=record)
        # Without the side positions, and without games with random moves.
        d = d[d["flags"] & 12 == 0]
        starts = np.flatnonzero(np.diff(d["ply"].astype(int)) <= 0) + 1
        ends = np.append(starts[1:], len(d))
        for g in rng.permutation(len(starts))[: 4 * args.count // len(args.records)]:
            i = rng.integers(starts[g], ends[g])
            # Not decided long ago.
            if abs(int(d["score"][i])) > 400 or d["ply"][i] > 200:
                continue
            fen = to_fen(d, i, starts[g])
            stm = -1 if d["flags"][i] & 1 else 1
            out.append({"src": "records", "ply": int(d["ply"][i]), "score": int(d["score"][i]) * stm, "pos": f"fen {fen}"})
    out = [out[i] for i in rng.permutation(len(out))[: args.count]]
    with open(args.out, "w") as f:
        f.writelines(json.dumps(p) + "\n" for p in out)
    print(len(out), "positions")


def board(r):
    squares, n = [None] * 64, 0
    for sq in range(64):
        if int(r["occ"]) >> sq & 1:
            code = int(r["pc"][n // 2]) >> (4 * (n & 1)) & 15
            squares[sq] = "PNBRQKpnbrqk"[code]
            n += 1
    return squares


def to_fen(d, i, start):
    b = board(d[i])
    rows = []
    for rank in range(7, -1, -1):
        row, gap = "", 0
        for piece in b[rank * 8: rank * 8 + 8]:
            if piece is None:
                gap += 1
                continue
            row += (str(gap) if gap else "") + piece
            gap = 0
        rows.append(row + (str(gap) if gap else ""))
    # Records do not keep castling rights: a king and a rook at home have
    # them nearly always.
    rights = "".join(c for c, k, r, kp, rp in
                     (("K", 4, 7, "K", "R"), ("Q", 4, 0, "K", "R"), ("k", 60, 63, "k", "r"), ("q", 60, 56, "k", "r"))
                     if b[k] == kp and b[r] == rp) or "-"
    # Plies since a pawn moved or a piece went.
    pawns = lambda b: [p if p in ("P", "p") else None for p in b]
    k = i
    while k > start and d["ply"][k] > d["ply"][k - 1]:
        a = board(d[k - 1])
        if pawns(a) != pawns(b) or 64 - a.count(None) != 64 - b.count(None):
            break
        k -= 1
    ply = int(d["ply"][i])
    return f"{'/'.join(rows)} {'wb'[d['flags'][i] & 1]} {rights} - {ply - int(d['ply'][k])} {ply // 2 + 1}"


# ----- Searches -----

class Engine:
    def __init__(self, path, *options):
        self.p = subprocess.Popen([path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        for o in ("Hash value 32",) + options:
            self.send(f"setoption name {o}")

    def send(self, line):
        self.p.stdin.write(line + "\n")
        self.p.stdin.flush()

    def go(self, position, nodes, fresh=True):
        """Best move and every line printed on the way."""
        if fresh:
            self.send("ucinewgame")
        self.send(f"position {position}")
        self.send(f"go nodes {nodes}")
        lines = []
        for line in self.p.stdout:
            t = line.split()
            if t[0] == "bestmove":
                return t[1], lines
            lines.append(t)
        raise RuntimeError("the engine has died on " + position)


def score_of(t):
    k = t.index("score")
    v = int(t[k + 2])
    return v if t[k + 1] == "cp" else (32000 - abs(v)) * (1 if v > 0 else -1)


def finished(lines):
    """(nodes, depth, score, line) of every iteration that was completed."""
    out = []
    for t in lines:
        if t[:2] == ["info", "depth"] and "lowerbound" not in t:
            out.append((int(t[t.index("nodes") + 1]), int(t[2]), score_of(t), t[t.index("pv") + 1:]))
    return out


def study(p, player, judge, judge_nodes):
    pos = p["pos"] if " moves " in p["pos"] else p["pos"] + " moves"
    move, lines = player.go(pos.removesuffix(" moves"), START)
    before = finished(lines)
    if not before or move == "0000":
        return None
    pos += f" {move}"
    reply, lines = judge.go(pos, REPLY)
    if not finished(lines):
        return None
    pos += f" {reply}"
    final, lines = player.go(pos, LONG, fresh=False)
    its = [t[3:] for t in lines if t[:3] == ["info", "string", "iter"]]
    if not its:
        return None
    changes = [t[3:] for t in lines if t[:3] == ["info", "string", "change"]]
    _, _, score, pv = before[-1]
    out = dict(p, at=pos, prev=score, expected=int(len(pv) > 1 and pv[0] == move and pv[1] == reply), final=final,
               iters=[[int(v) if v.lstrip("-").isdigit() else v for v in t] for t in its],
               changes=[[int(n), m] for n, m in changes])
    held = {t[3] for t in out["iters"] if t[1] >= FROM} | {final}
    out["judge"] = {}
    if len(held) > 1:
        for m in sorted(held):
            _, lines = judge.go(f"{pos} {m}", judge_nodes)
            # The children's side to move is the opponent. No line at all:
            # the move ends the game, and None stands for that.
            out["judge"][m] = [(n, d, -s) for n, d, s, _ in finished(lines)[-6:]] or None
    return out


def judge_again(p, judge, nodes):
    moves = {m: finished(judge.go(f"{p['at']} {m}", nodes)[1])[-6:] for m in p["judge"]}
    return {"pos": p["pos"], "judge": {m: [(n, d, -s) for n, d, s, _ in t] or None for m, t in moves.items()}}


def collect(args):
    again = args.mode == "judge"
    with open(args.positions) as f:
        todo = [json.loads(line) for line in f]
    if again:
        todo = [p for p in todo if p["judge"]]
    part, parts = map(int, args.part.split("/"))
    todo = todo[part::parts]
    done = set()
    if os.path.exists(args.out):
        with open(args.out) as f:
            done = {json.loads(line)["pos"] for line in f}
    work = queue.SimpleQueue()
    for p in todo:
        if p["pos"] not in done:
            work.put(p)
    lock = threading.Lock()
    f = open(args.out, "a")

    def run():
        player = None if again else Engine(args.engine, "tm_log value 1")
        judge = Engine(args.engine)
        while not os.path.exists(args.out + ".stop"):
            try:
                p = work.get_nowait()
            except queue.Empty:
                return
            r = judge_again(p, judge, args.judge) if again else study(p, player, judge, args.judge)
            if r:
                with lock:
                    f.write(json.dumps(r) + "\n")
                    f.flush()

    threads = [threading.Thread(target=run) for _ in range(args.threads)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()


# ----- What stopping costs -----
#
# A position's searches give, for every finished iteration, the nodes spent,
# the signals known then, and the worth of the move held then. A rule is the
# logarithm of a factor per iteration: it stops at the first iteration that
# has spent factor * budget nodes, and inside an iteration at the hard limit.

# Centipawns to expected score, from the results of 465 of our own games.
CP = 85
# The hard limit in soft budgets, and the average nodes compared.
HARD = 5 / 0.98
BUDGETS = [40_000 * 2 ** (k / 3) for k in range(10)]
MATE = 30_000


class Study:
    def __init__(self, files, second=None):
        import numpy as np
        self.np = np
        rows = [json.loads(line) for f in files for line in open(f)]
        again = {r["pos"]: r["judge"] for r in map(json.loads, open(second))} if second else {}
        if second:
            rows = [r for r in rows if not r["judge"] or r["pos"] in again]
        first = lambda r: next((i for i, t in enumerate(r["iters"]) if t[1] >= FROM), len(r["iters"]))
        self.rows = rows = [r for r in rows if len(r["iters"]) - first(r) >= 3 and r["iters"][0][12] > 1]
        shape = (len(rows), max(len(r["iters"]) - first(r) for r in rows))
        self.nodes = np.full(shape, np.inf)
        self.worth = np.zeros(shape)
        self.other = np.zeros(shape)
        self.last = np.zeros(shape[0], int)
        self.inside, self.hard, signals = [], [], {}
        for p, r in enumerate(rows):
            k = first(r)
            its = r["iters"]
            worth = self.judged(r, r["judge"])
            other = self.judged(r, again[r["pos"]]) if r["pos"] in again else worth
            self.inside.append([(n, worth.get(m)) for n, m in r["changes"]])
            self.last[p] = len(its) - k - 1
            for i, known in enumerate(self.signals(r)):
                if i < k:
                    continue
                self.nodes[p, i - k] = its[i][1]
                self.worth[p, i - k] = worth.get(its[i][3], 0)
                self.other[p, i - k] = other.get(its[i][3], 0)
                for name, x in known.items():
                    if name not in signals:
                        signals[name] = np.zeros(shape)
                    signals[name][p, i - k] = x
        self.z = signals
        self.final = np.array([[i <= self.last[p] and r["iters"][i - self.last[p] - 1][3] == r["final"]
                                for i in range(shape[1])] for p, r in enumerate(rows)])
        # Time is not worth moving from a won game to a level one, so every
        # rule gets the same average time in each band of the score.
        self.band = np.digitize(signals["score level"][:, 0], [40, 120])

    def judged(self, r, judge):
        """Expected score of each judged move against the long search's."""
        score = lambda cp: 1 / (1 + math.exp(-min(max(cp, -2000), 2000) / CP))
        mate = r["iters"][-1][2] >= MATE
        v = {m: sum(score(t[2]) for t in e[-2:]) / len(e[-2:]) if e else (1.0 if mate else 0.5) for m, e in judge.items()}
        return {m: x - v[r["final"]] for m, x in v.items()} if v else {r["final"]: 0.0}

    def signals(self, r):
        """What is known after each iteration; larger should mean more time."""
        its = r["iters"]
        clip = lambda x, a, b: min(max(x, a), b)
        stable, unsettled, best, since = 0, 0.0, None, 1
        for i, (depth, nodes, score, move, spent, spent_now, _, spent_next, lows, highs, ev, corr, legal) in enumerate(its):
            before = its[i - 1] if i else its[0]
            stable = stable + 1 if move == best else 0
            unsettled = 0.7 * unsettled + (move != best)
            if move != best:
                since, best = max(before[1] if i else 0, 1), move
            quiet = abs(score) < MATE
            fall = lambda old: clip(old - score, -15, 50) if quiet and abs(old) < MATE else 0
            share, drop = spent / nodes, 0.86
            if quiet:
                drop += 0.010 * (before[2] - score if abs(before[2]) < MATE else 0)
                drop += 0.025 * (r["prev"] - score if abs(r["prev"]) < MATE else 0)
            window = [t[2] for t in its[max(i - 4, 0): i + 1]]
            yield {
                "today's rule": math.log((1.5 - share) * 1.48 * (1.3 - 0.05 * min(stable, 10)))
                + (math.log(clip(drop, 0.81, 1.5)) if quiet else 0),
                "best move's share of nodes": math.log(1.5 - share),
                "its share in this iteration": math.log(1.5 - spent_now / max(nodes - (before[1] if i else 0), 1)),
                "second move's nodes / best's": clip(spent_next / max(spent, 1), 0, 1),
                "iterations since a change": -min(stable, 10),
                "nodes since a change": -clip(math.log(nodes / since), 0, 4),
                "changes of move, fading": min(unsettled, 3),
                "fall from last iteration": fall(before[2]),
                "fall from last search": fall(r["prev"]),
                "range of the last five scores": clip(max(window) - min(window), 0, 60),
                "a fail low in it": lows > 0,
                "a fail high in it": highs > 0,
                "size of the correction": min(abs(corr), 60),
                "score against evaluation": min(abs(score - ev), 100) if abs(ev) < MATE and quiet else 0,
                "legal moves": math.log(legal),
                "reply was expected": -r["expected"],
                "in check": -(ev >= MATE),
                "best move recaptures": -(move[2:4] == r["at"][-2:] if len(r["at"].split()[-1]) == 4 else False),
                "score level": min(abs(score), 400),
                "ply": -min(r["ply"], 140),
            }

    def reach(self, factor):
        """The budget (its logarithm) at which each iteration, or one before
        it, is the last."""
        return self.np.maximum.accumulate(self.np.log(self.nodes) - factor, 1).astype("f4")

    def stop(self, reach, budget, hard, exact=True):
        """Nodes spent, and the expected score lost, at every position."""
        np = self.np
        rows = np.arange(len(self.nodes))
        j = np.minimum((reach < np.log(budget)[:, None]).sum(1), (self.nodes < hard[:, None]).sum(1))
        j = np.minimum(j, self.last)
        nodes = self.nodes[rows, j]
        spent = np.minimum(nodes, hard)
        if not exact:
            return spent
        lost = -self.worth[rows, j]
        for p in np.where(nodes > spent)[0]:
            k = max(j[p] - 1, 0)
            lost[p] = -self.worth[p, k]
            for n, w in self.inside[p]:
                if self.nodes[p, k] < n <= spent[p] and w is not None:
                    lost[p] = -w
        return spent, lost

    def play(self, reach, average, hard=None):
        """The same with the budget that spends `average` in every band. The
        hard limit is that of today's rule, whatever the scale of `reach`."""
        np = self.np
        lo, hi = np.full(3, np.log(average / 30)), np.full(3, np.log(average * 8))
        limit = lambda b: b * HARD if hard is None else hard
        for _ in range(16):
            b = np.exp((lo + hi) / 2)[self.band]
            spent = self.stop(reach, b, limit(b), False)
            more = np.array([spent[self.band == k].mean() < average for k in range(3)])
            lo, hi = np.where(more, (lo + hi) / 2, lo), np.where(more, hi, (lo + hi) / 2)
        b = np.exp((lo + hi) / 2)[self.band]
        return *self.stop(reach, b, limit(b)), b

    def losses(self, factor, hard=1.0):
        """Percent of expected score lost, position by average budget."""
        if not self.hard:
            today = self.reach(self.z["today's rule"])
            self.hard = [HARD * self.play(today, t)[2] for t in BUDGETS]
        reach = self.reach(factor)
        return 100 * self.np.stack([self.play(reach, t, hard * h)[1] for t, h in zip(BUDGETS, self.hard)], 1)

    def oracle(self, average, seen):
        """Loss of the best stops at equal average time, chosen by `seen`."""
        np = self.np
        rows = np.arange(len(self.nodes))
        cost = np.where(np.isinf(self.nodes), 1e12, self.nodes)
        lo, hi = -25.0, 0.0
        for _ in range(40):
            mid = (lo + hi) / 2
            j = (np.exp(mid) * cost - seen).argmin(1)
            lo, hi = (mid, hi) if self.nodes[rows, j].mean() > average else (lo, mid)
        return self.nodes[rows, j].mean(), -100 * self.worth[rows, j]


def fit(args):
    s = Study(args.data, args.second)
    np = s.np
    count = len(s.rows)
    margin = lambda x: f"{x.mean():+.4f} +- {x.std() / count ** 0.5:.4f}"
    held = ~np.isinf(s.nodes)
    today = s.z["today's rule"]
    changes = lambda w: np.log1p(w * s.z["changes of move, fading"])
    wide = np.where(held, s.z["legal moves"] - math.log(38), 0)
    rule = today + changes(args.changes) + args.wide * wide
    print(f"{count} positions; the same move from {FROM} nodes to {LONG}: {np.mean([not r['judge'] for r in s.rows]):.1%}")
    print("Losses are percent of expected score a move against the move of the long search; +- is one standard error.")

    none, now, new = s.losses(0 * today), s.losses(today), s.losses(rule)
    print("\naverage nodes    no rule   today     new   knows the last move   knows the judge   new rule's time, same budget")
    for i, t in enumerate(BUDGETS):
        nodes, known = s.oracle(t, np.where(s.final, 0, -1.0))
        _, best = s.oracle(t, s.other)
        spent = s.stop(s.reach(rule), s.hard[i] / HARD, s.hard[i])[0]
        print(f"{t:10.0f} {none[:, i].mean():12.3f} {now[:, i].mean():7.3f} {new[:, i].mean():7.3f}"
              f" {known.mean():9.3f} at {nodes:7.0f} {best.mean():12.3f} {spent.mean() / t:20.3f}")
    high = lambda x: margin(x[:, 5:].mean(1))
    print("today against no rule", margin((none - now).mean(1)), "  from 127,000 nodes", high(none - now))
    print("new against today    ", margin((now - new).mean(1)), "  from 127,000 nodes", high(now - new))

    # Held out: the constants chosen on nine tenths, the loss on the rest.
    part = np.random.default_rng(0).permutation(count) % 10

    def held_out(base, options):
        gains = np.stack([(base - o).mean(1) for o in options])
        pick = [gains[:, part != k].mean(1).argmax() for k in range(10)]
        return np.concatenate([gains[pick[k], part == k] for k in range(10)]), pick

    grid = [(a, w, b) for a in (1, 1.2, 1.4, 1.6) for w in (0, 0.25, 0.5, 1) for b in (0, 0.25, 0.5, 0.75)]
    gain, pick = held_out(now, [s.losses(a * today + changes(w) + b * wide) for a, w, b in grid])
    print("chosen on the other nine tenths:", margin(gain))
    print("  power of today's rule, weight of a change, power of the legal moves:", *sorted({grid[k] for k in pick}))

    print(f"\n{'signal':32s} {'tells a change':>14s} {'alone':>18s} {'added to today':>19s}")
    at = (s.nodes >= 100_000).argmax(1)
    rows = np.arange(count)
    change = ~s.final[rows, at]
    for name, z in s.z.items():
        x = z[rows, at]
        rank = np.unique(x, return_inverse=True)[1]
        seen = np.bincount(rank)
        middle = (np.cumsum(seen) - (seen - 1) / 2)[rank]
        area = (middle[change].sum() - change.sum() * (change.sum() + 1) / 2) / change.sum() / (~change).sum()
        z = np.where(held, (z - z[held].mean()) / z[held].std(), 0)
        alone = held_out(none, [none] + [s.losses(w * z) for w in (-0.3, 0.3, 0.6)])[0]
        added = held_out(now, [now] + [s.losses(today + w * z) for w in (-0.2, 0.1, 0.2, 0.4)])[0]
        print(f"{name:32s} {area:14.3f} {margin(alone):>18s} {margin(added):>19s}", flush=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="mode", required=True)
    a = sub.add_parser("positions")
    a.add_argument("out")
    a.add_argument("--records", nargs="+", required=True)
    a.add_argument("--count", type=int, default=6000)
    a.add_argument("--seed", type=int, default=1)
    for mode in ("collect", "judge"):
        a = sub.add_parser(mode)
        a.add_argument("positions")
        a.add_argument("out")
        a.add_argument("--engine", required=True)
        a.add_argument("--threads", type=int, default=2)
        a.add_argument("--part", default="0/1", help="i/n: every n-th position from the i-th")
        a.add_argument("--judge", type=int, default=JUDGE, help="nodes for each move judged")
    a = sub.add_parser("fit")
    a.add_argument("data", nargs="+")
    a.add_argument("--second", help="file of the mode judge: its scores choose for the oracle")
    a.add_argument("--changes", type=float, default=0.5, help="the new rule's weight of a change of move")
    a.add_argument("--wide", type=float, default=0.5, help="and its power of the number of legal moves")
    args = ap.parse_args()
    {"positions": positions, "collect": collect, "judge": collect, "fit": fit}[args.mode](args)


if __name__ == "__main__":
    main()
