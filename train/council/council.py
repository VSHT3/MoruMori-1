#!/usr/bin/env python3
"""One label for every row from several of our own networks: a council.

    council.py sample OUT --data FILES...            held-out positions with the results of their games
    council.py fit SAMPLE NET.nnue... --out M.json   one answer in centipawns out of the networks' answers
    council.py read SAMPLE M.json... --nets FOLDER   how much each mixture knows about the results of a sample's games
    council.py label ROWS... --nets NET.nnue... --out DIR      every network's answer for every row, once
    council.py mix ROWS... --labels DIR --mixture M.json --out DIR   row files whose score is the mixture's answer

The answers are those of the networks alone: no search score, no look-ahead, no result goes into a label. The results
of held-out games decide only how much each network counts at each number of men. A mixture is a table: for 2 to 32 men
one weight per network, label = sum of weight x centipawns. Its size is that of the first network (mean absolute
value at each number of men), because the search's margins are made for that size and every arm has to have the same.

`label` and `mix` go on where they were stopped. `label` writes, beside the answers of a row file, a journal with the
sha256 of every network and a hash of the rows and of the answers of every stretch; `mix` checks all of them, so that no
label can come from another network or stand at another row.
"""

import argparse
import hashlib
import json
import os
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from nets import RECORD, Nets, sha256  # noqa: E402

CHUNK = 1 << 22  # rows of a stretch
UNIT = 4  # answers are kept in quarters of a centipawn
MOST = 4000  # train.py drops rows with a larger score
K = 105.0  # centipawns per unit of log odds at which our networks foretell results best, about
GROUPS = 8
JUDGE_K = 105.0  # a judge's answers are log odds in this unit (prof/labels.py)


def digest(a):
    return hashlib.blake2b(memoryview(np.ascontiguousarray(a)).cast("B"), digest_size=12).hexdigest()


def men_of(rows):
    return np.bitwise_count(rows[:, :8].copy().view("<u8")[:, 0]).astype(np.int64)


def chance(x):
    return 1 / (1 + np.exp(-np.clip(x, -40, 40)))


def mover(rows):
    """+1 where White is to move, -1 where Black is: scores in records are White's."""
    return np.where(rows[:, 27] & 1, -1, 1)


def score_of(rows):
    return rows[:, 24:26].copy().view("<i2")[:, 0].astype(np.int64)


# ---- samples of held-out games ----


def sample(args):
    """Quiet positions of games no network was trained on, with their games' results.

    From the start of each file, which every training of ours leaves out, or with --stretches from places all over files
    that are newer than the networks. The same draw as nimue's netlab/ownrows.py, so its rows come out again."""
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    import train as T

    files = [f for f in args.data if os.path.getsize(f) // RECORD > args.min_rows]
    files = [files[i] for i in np.random.default_rng(args.seed).permutation(len(files))[: args.files]]
    rows, games, source = [], [], []
    for i, path in enumerate(files):
        total = os.path.getsize(path) // RECORD
        starts = [0] if not args.stretches else np.linspace(0, total - args.head - 1000, args.stretches).astype(int).tolist()
        for s, start in enumerate(starts):
            d = np.fromfile(path, np.uint8, count=(args.head + 1000) * RECORD, offset=start * RECORD).reshape(-1, RECORD)
            ply = T.plies(d)
            game = np.cumsum(np.r_[True, ply[1:] <= ply[:-1] - 2])
            use = ((d[:, 27] & 14) == 0) & (np.abs(score_of(d)) <= MOST) & ~T.false_draws(d)
            use[args.head:] = False
            if start:
                use &= game > 1  # the stretch began in the middle of a game
            j = np.flatnonzero(use)
            j = j[np.random.default_rng(i + 1000 * s).random(len(j)) < args.share]
            rows.append(d[j])
            games.append(game[j] + i * 10**6 + s * 10**4 * 5)
            source.append(np.full(len(j), i))
    rows = np.concatenate(rows)
    np.savez(args.out.with_suffix(".npz"), game=np.unique(np.concatenate(games), return_inverse=True)[1], of=np.concatenate(source),
             files=np.array(files))
    rows.tofile(args.out.with_suffix(".bin"))
    print(f"{len(rows):,} positions of {len(np.unique(np.concatenate(games))):,} games from {len(files)} files -> {args.out.with_suffix('.bin')}")


class Sample:
    def __init__(self, path):
        path = Path(path)
        self.path, self.rows = path, np.fromfile(path.with_suffix(".bin"), np.uint8).reshape(-1, RECORD)
        self.game = np.load(path.with_suffix(".npz"))["game"]
        assert len(self.game) == len(self.rows), f"{path}: the two files do not belong together"
        white = mover(self.rows) > 0
        self.men, self.y = men_of(self.rows), np.where(white, self.rows[:, 26], 2 - self.rows[:, 26].astype(int)) / 2
        self.own, self.games = score_of(self.rows) * mover(self.rows) * 1.0, int(self.game.max()) + 1
        self.fold = np.random.default_rng(4).integers(0, 2, self.games)[self.game]
        self.group = np.minimum((self.men - 2) // 4, GROUPS - 1)

    def ruler(self, v):
        """Chances from centipawns: one factor per eight groups of men, fitted on the other half of the games."""
        p, ks = np.zeros(len(v)), np.geomspace(50, 400, 60)
        for b in range(GROUPS):
            for q in (0, 1):
                a, e = (self.group == b) & (self.fold != q), (self.group == b) & (self.fold == q)
                if a.any():
                    k = min(ks, key=lambda k: ((chance(v[a] / k) - self.y[a]) ** 2).mean())
                    p[e] = chance(v[e] / k)
        return p

    def error(self, p, base, use=None):
        """Mean squared error to the result, x 1e5, minus that of `base`, and its 95% margin by games."""
        d = ((p - self.y) ** 2 - (base - self.y) ** 2) * (1 if use is None else use)
        s, c = np.bincount(self.game, d, self.games), np.bincount(self.game, None if use is None else use, self.games)
        m = s.sum() / c.sum()
        return 1e5 * m, 1.96e5 * np.sqrt(((s - m * c) ** 2).sum()) / c.sum()

    def line(self, name, v, base):
        p = self.ruler(v)
        parts = " ".join(f"{t} {self.error(p, base, (self.men >= a) & (self.men <= b))[0]:+5.0f}"
                         for t, a, b in (("2-9", 2, 9), ("10-16", 10, 16), ("17-23", 17, 23), ("24-32", 24, 32)))
        e, m = self.error(p, base)
        print(f"{name:44s} {e:+6.0f} +/- {m:2.0f} | {parts}", flush=True)
        return e


# ---- the mixture ----


def terms(answers, men):
    """Each network's centipawns times 1, x, x^2 with x the number of men, in units of log odds."""
    x = men / 16.0 - 1
    v = np.clip(answers, -MOST, MOST) / K
    return np.concatenate([v * f[:, None] for f in (np.ones_like(x), x, x * x)], 1)


def solve(phi, y, nets, ridge=30.0, rounds=12):
    """The weights with which chance(phi w) has the least squared error to the results; drawn towards equal shares."""
    start = np.zeros(phi.shape[1])
    start[:nets] = 1 / nets
    w = start.copy()
    for _ in range(rounds):
        p = chance(phi @ w)
        g = phi * (p * (1 - p))[:, None]
        w = w - np.linalg.solve(g.T @ g + ridge * np.eye(len(w)), g.T @ (p - y) + ridge * (w - start))
    return w


def table(w, nets):
    """Weights per number of men (2 to 32), one row each."""
    x = np.arange(33) / 16.0 - 1
    return w[:nets] + x[:, None] * w[nets: 2 * nets] + (x * x)[:, None] * w[2 * nets:]


def sized(weights, answers, men):
    """The table times one factor per number of men, so that the mixture's mean absolute answer is the first network's there."""
    v = np.clip(answers, -MOST, MOST)
    mixed, n = np.abs((v * weights[men]).sum(1)), np.bincount(men, minlength=33)
    a, b = np.bincount(men, np.abs(v[:, 0]), 33), np.bincount(men, mixed, 33)
    near = np.exp(-0.5 * ((np.arange(33)[:, None] - np.arange(33)) / 1.5) ** 2)  # neighbours help where rows are few
    a, b = near @ (a / np.maximum(n, 1) * np.minimum(n, 5000)), near @ (b / np.maximum(n, 1) * np.minimum(n, 5000))
    return weights * (a / np.maximum(b, 1e-9))[:, None]


def answer(weights, answers, men):
    return (np.clip(answers, -MOST, MOST) * weights[men]).sum(1)


def judge_answers(path, rows):
    a = np.fromfile(path, np.float16).reshape(-1, 2)
    if len(a) != rows:
        sys.exit(f"{path}: {len(a):,} answers for {rows:,} rows")
    return np.where((a == 0).all(1), np.nan, a[:, 0].astype(np.float32) * JUDGE_K)


def with_judge(answers, judge):
    """The judge as one more column; where it gave no answer the networks' mean stands for it."""
    return np.c_[answers, np.where(np.isnan(judge), answers.mean(1), judge)]


def fit(args):
    s = Sample(args.sample)
    nets = Nets(args.nets)
    for n, f in zip(nets.names, nets.facts()):
        print(f"  {n}: {f}")
    a, n = nets.evaluate(s.rows, args.threads), len(args.nets)
    if args.judge:
        a, n = with_judge(a, judge_answers(args.judge_answers, len(s.rows))), n + 1
    phi = terms(a, s.men)
    held = np.zeros(len(s.rows))
    for q in (0, 1):  # each half of the games judged with weights from the other half
        train, test = s.fold != q, s.fold == q
        w = sized(table(solve(phi[train], s.y[train], n), n), a[train], s.men[train])
        held[test] = answer(w, a[test], s.men[test])
    base = s.ruler(a[:, 0])
    print(f"{len(s.rows):,} positions of {s.games:,} games; squared error to the result minus {nets.names[0]}'s, x 1e-5, lower is better")
    names = nets.names + (["judge"] if args.judge else [])
    for i, name in enumerate(names):
        s.line(name, a[:, i], base)
    s.line("plain mean of all", a.mean(1), base)
    s.line("THE MIXTURE (weights from other games)", held, base)
    s.line("(the rows' own search score)", s.own, base)
    weights = sized(table(solve(phi, s.y, n), n), a, s.men)
    out = {"nets": [{"name": x, "sha256": h} for x, h in zip(nets.names, nets.sha256)],
           "judge": {"name": Path(args.judge).stem, "sha256": sha256(args.judge)} if args.judge else None,
           "sample": {"rows": len(s.rows), "games": s.games, "hash": digest(s.rows)},
           "weights": {str(m): [round(float(x), 5) for x in weights[m]] for m in range(2, 33)}}
    args.out.write_text(json.dumps(out, indent=1) + "\n")
    print("weights at 6, 12, 20 and 28 men:")
    for i, name in enumerate(names):
        print(f"  {name:20s} " + " ".join(f"{weights[m, i]:+.2f}" for m in (6, 12, 20, 28)))
    print(f"wrote {args.out}")


def alone(args):
    """The mixture that is one network as it is: the control."""
    args.out.write_text(json.dumps({"nets": [{"name": Path(args.net).stem, "sha256": sha256(args.net)}], "judge": None, "sample": None,
                                    "weights": {str(m): [1.0] for m in range(2, 33)}}, indent=1) + "\n")
    print(f"wrote {args.out}")


class Mixture:
    def __init__(self, path):
        self.path, self.hash = Path(path), sha256(path)
        m = json.loads(self.path.read_text())
        self.nets, self.judge = [x["sha256"] for x in m["nets"]], m["judge"]
        self.names = [x["name"] for x in m["nets"]]
        self.weights = np.zeros((33, len(self.nets) + bool(self.judge)))
        for k, w in m["weights"].items():
            self.weights[int(k)] = w


def read(args):
    s = Sample(args.sample)
    found = {}
    for path in sorted(args.nets.glob("*.nnue")):
        found.setdefault(path.stem, path)
    judge = judge_answers(args.judge_answers, len(s.rows)) if args.judge_answers else None
    base = None
    print(f"{s.path.name}: {len(s.rows):,} positions of {s.games:,} games; error to the result minus the first network's, x 1e-5")
    for m in map(Mixture, args.mixtures):
        nets = Nets([found[n] for n in m.names])
        if nets.sha256 != m.nets:
            sys.exit(f"{m.path}: a network in {args.nets} is not the one the mixture was fitted with")
        a = nets.evaluate(s.rows, args.threads)
        if base is None:
            base = s.ruler(a[:, 0])
            for i, n in enumerate(m.names[1:], 1):
                s.line(n, a[:, i], base)
            s.line("plain mean", a.mean(1), base)
        if m.judge:
            if judge is None:
                print(f"{m.path.stem}: needs --judge-answers")
                continue
            a = with_judge(a, judge)
        s.line(m.path.stem, answer(m.weights, a, s.men), base)
    for path in args.beside:
        s.line(Path(path).stem, Nets([path]).evaluate(s.rows, args.threads)[:, 0], base)
    s.line("(the rows' own search score)", s.own, base)


# ---- labels for whole files ----


class Journal:
    """What stands beside a file of answers: the networks and rows they belong to, then a line per finished stretch."""

    def __init__(self, folder, rows):
        self.rows = Path(rows)
        self.data, self.path = folder / (self.rows.name + ".i16"), folder / (self.rows.name + ".journal")
        self.count = self.rows.stat().st_size // RECORD

    def read(self):
        if not self.path.exists():
            return None, []
        lines = []
        for line in self.path.read_text().splitlines():
            try:
                lines.append(json.loads(line))
            except ValueError:
                break  # the last line of an interrupted run
        return (lines[0], lines[1:]) if lines else (None, [])

    def stretches(self):
        return [(a, min(a + CHUNK, self.count)) for a in range(0, self.count, CHUNK)]


def rows_at(path, first, last):
    with open(path, "rb", buffering=0) as f:
        a = np.fromfile(f, np.uint8, count=(last - first) * RECORD, offset=first * RECORD).reshape(-1, RECORD)
        os.posix_fadvise(f.fileno(), first * RECORD, (last - first) * RECORD, os.POSIX_FADV_DONTNEED) if hasattr(os, "posix_fadvise") else None
    assert len(a) == last - first, f"{path}: shorter than it was"
    return a


def label(args):
    nets = Nets(args.nets)
    args.out.mkdir(parents=True, exist_ok=True)
    head = {"nets": dict(zip(nets.names, nets.sha256)), "unit": UNIT, "chunk": CHUNK}
    width, began, new = 2 * len(args.nets), time.time(), 0
    for rows in args.rows:
        j = Journal(args.out, rows)
        want = {**head, "rows": j.rows.name, "count": j.count}
        have, done = j.read()
        if have is not None and have != want:
            sys.exit(f"{j.path}: belongs to other networks or another row file; use another --out or delete it")
        with open(j.data, "ab"):
            pass
        good = 0
        with open(j.data, "rb") as f:  # what an interrupted run left behind is checked before it counts
            for line, (a, b) in zip(done, j.stretches()):
                if digest(np.frombuffer(f.read((b - a) * width), np.uint8)) != line["answers"]:
                    break
                good += 1
        if good and digest(rows_at(rows, *j.stretches()[good - 1])) != done[good - 1]["rows"]:
            sys.exit(f"{rows}: other rows than those the answers in {args.out} belong to")
        if have is None or good < len(j.stretches()):  # also takes away a line torn by an interruption
            j.path.with_suffix(".tmp").write_text("".join(json.dumps(x) + "\n" for x in [want, *done[:good]]))
            j.path.with_suffix(".tmp").replace(j.path)
        os.truncate(j.data, sum(b - a for a, b in j.stretches()[:good]) * width)
        todo = j.stretches()[good:]
        with open(j.data, "ab") as out, open(j.path, "a") as journal, ThreadPoolExecutor(1) as reader:
            ahead = [reader.submit(rows_at, rows, *todo[0])] if todo else []
            for i, (a, b) in enumerate(todo):
                d = ahead.pop(0).result()
                if i + 1 < len(todo):
                    ahead.append(reader.submit(rows_at, rows, *todo[i + 1]))
                v = np.clip(np.rint(nets.evaluate(d, args.threads) * UNIT), -32767, 32767).astype("<i2")
                out.write(v.tobytes())
                out.flush()
                os.fsync(out.fileno())
                journal.write(json.dumps({"first": a, "rows": digest(d), "answers": digest(v)}) + "\n")
                journal.flush()
                new += b - a
                print(f"{j.rows.name}: {b:,} of {j.count:,} rows, {new / (time.time() - began) / 1e3:,.0f}k rows/s", flush=True)
    print(f"LABELS WHOLE: {len(args.rows)} files, {len(args.nets)} networks", flush=True)


def mix(args):
    m = Mixture(args.mixture)
    args.out.mkdir(parents=True, exist_ok=True)
    totals = np.zeros((3, 33))

    def one(rows):
        j = Journal(args.labels, rows)
        head, done = j.read()
        if head is None or len(done) != len(j.stretches()) or head["count"] != j.count:
            sys.exit(f"{j.path}: not finished; run `label` again")
        order = list(head["nets"].values())
        if any(h not in order for h in m.nets):
            sys.exit(f"{m.path}: needs a network whose answers are not in {args.labels}")
        pick = [order.index(h) for h in m.nets]
        target, mark = args.out / j.rows.name, args.out / (j.rows.name + ".of")
        said = f"{m.hash} {done[0]['rows']} {j.count}\n"
        if target.exists() and mark.exists() and mark.read_text() == said and target.stat().st_size == j.count * RECORD:
            return f"{j.rows.name}: there already", None
        judge = None
        if m.judge:
            if not args.judge_answers:
                sys.exit(f"{m.path}: needs --judge-answers")
            judge = np.memmap(args.judge_answers / (j.rows.stem + ".static"), np.float16, "r").reshape(-1, 2)
            assert len(judge) == j.count, f"the judge answered for {len(judge):,} of {j.count:,} rows of {rows}"
        part, sums, silent, cross = target.with_suffix(".part"), np.zeros((3, 33)), 0, np.zeros(3)
        with open(j.data, "rb") as f, open(part, "wb") as out:
            for line, (a, b) in zip(done, j.stretches()):
                d = rows_at(rows, a, b)
                raw = np.frombuffer(f.read((b - a) * 2 * len(order)), "<i2").reshape(-1, len(order))
                if digest(d) != line["rows"] or digest(raw) != line["answers"]:
                    sys.exit(f"{rows}, rows {a:,} to {b:,}: rows or answers are not those of the journal")
                v, men = raw[:, pick].astype(np.float32) / UNIT, men_of(d)
                if judge is not None:
                    h = np.asarray(judge[a:b]).astype(np.float32)
                    h = np.where((h == 0).all(1), np.nan, h[:, 0] * JUDGE_K)
                    silent += int(np.isnan(h).sum())
                    v = with_judge(v, h)
                w = np.clip(np.rint(answer(m.weights, v, men)), -MOST, MOST) * mover(d)
                old = np.clip(score_of(d), -1500, 1500) / 1500
                new = np.clip(w, -1500, 1500) / 1500
                cross += (old @ new, old @ old, new @ new)
                sums += np.stack([np.bincount(men, minlength=33), np.bincount(men, np.abs(w), 33), np.bincount(men, np.abs(v[:, 0]), 33)])
                d[:, 24:26] = w.astype("<i2").view(np.uint8).reshape(-1, 2)
                out.write(d.tobytes())
        fits = cross[0] / np.sqrt(cross[1] * cross[2])
        if fits < 0.8:  # 0.93 to 0.97 when all is well
            sys.exit(f"{rows}: labels and the rows' own scores agree by {fits:.2f} only: the answers stand at other rows")
        part.replace(target)
        mark.write_text(said)
        return f"{j.rows.name}: {j.count:,} rows, agreement with the rows' scores {fits:.3f}" + (f", judge silent on {silent:,}" if judge is not None else ""), sums

    with ThreadPoolExecutor(args.workers) as pool:
        for text, sums in pool.map(one, args.rows):
            print(text, flush=True)
            if sums is not None:
                totals += sums
    if totals[0].sum():
        n = np.maximum(totals[0], 1)
        print("mean size of the label / of the first network, by men: " + " ".join(
            f"{k}: {totals[1][k] / n[k]:.0f}/{totals[2][k] / n[k]:.0f}" for k in (4, 8, 12, 16, 20, 24, 28, 32)))
    print(f"ROWS WHOLE: {len(args.rows)} files with the answers of {m.path.name} in {args.out}", flush=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="what", required=True)
    p = sub.add_parser("sample")
    p.add_argument("out", type=Path)
    p.add_argument("--data", nargs="+", required=True)
    p.add_argument("--files", type=int, default=400)
    p.add_argument("--min-rows", type=int, default=2_500_000)
    p.add_argument("--head", type=int, default=16_000, help="records of a stretch")
    p.add_argument("--stretches", type=int, default=0, help="this many stretches all over each file in place of its start")
    p.add_argument("--share", type=float, default=0.12)
    p.add_argument("--seed", type=int, default=11)
    p.set_defaults(run=sample)
    p = sub.add_parser("fit")
    p.add_argument("sample", type=Path)
    p.add_argument("nets", nargs="+")
    p.add_argument("--judge", help="weights file of a large static network whose answers are already written")
    p.add_argument("--judge-answers", type=Path, help="its answers for the sample")
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--threads", type=int, default=1)
    p.set_defaults(run=fit)
    p = sub.add_parser("alone")
    p.add_argument("net")
    p.add_argument("--out", type=Path, required=True)
    p.set_defaults(run=alone)
    p = sub.add_parser("read")
    p.add_argument("sample", type=Path)
    p.add_argument("mixtures", nargs="+")
    p.add_argument("--nets", type=Path, required=True)
    p.add_argument("--judge-answers", type=Path)
    p.add_argument("--beside", nargs="*", default=[], help="further networks to read on the same games")
    p.add_argument("--threads", type=int, default=1)
    p.set_defaults(run=read)
    p = sub.add_parser("label")
    p.add_argument("rows", nargs="+")
    p.add_argument("--nets", nargs="+", required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--threads", type=int, default=os.cpu_count())
    p.set_defaults(run=label)
    p = sub.add_parser("mix")
    p.add_argument("rows", nargs="+")
    p.add_argument("--labels", type=Path, required=True)
    p.add_argument("--mixture", type=Path, required=True)
    p.add_argument("--judge-answers", type=Path, help="folder of the judge's .static files")
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--workers", type=int, default=3)
    p.set_defaults(run=mix)
    args = ap.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
