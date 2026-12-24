#!/usr/bin/env python3
"""A gate for searches without games: how far short searches stand from deep ones.

  scripts/exam.py run ENGINE POSITIONS OUT NODES [--threads 8] [--hash 64] [--chance N] [name=value ...]
  scripts/exam.py compare NEW BASE JUDGE [JUDGE ...] [--from 65536]

POSITIONS: one line each, `id<TAB>fen` or `id<TAB>fen moves e2e4 ...`. `run` searches every
position from empty tables and writes `id<TAB>depth:score:nodes ...<TAB>move`; it goes on where
an earlier run stopped. `--chance N` lets another short search go first, so that the same
build gives another run of equal worth: 95% of the noise is such chance.

`compare` prints the squared error of NEW against BASE at every doubling of the nodes, in
percent of the base's; less is better. The judges are builds of ours searched to at least five
times the nodes read, never one of the two examined, its twin, parent or child: a program
agrees with itself, and a judge that saw no deeper than the examined ones holds back whatever
sees deeper. Told right: a loss of 77 Elo, a gain of 40 to 50. Not told: single rules worth
1 to 4 Elo (168 of them, correlation with the games 0.09 +/- 0.08). See EXPERIMENTS.md, "An exam for searches".
"""

import argparse
import os
import queue
import subprocess
import threading

OPENERS = ("", " moves e2e4", " moves d2d4 g8f6", " moves c2c4 e7e5 b1c3")


def run(a):
    done = set()
    if os.path.exists(a.out):
        with open(a.out) as f:
            done = {line.split("\t")[0] for line in f if line.endswith("\n")}
    todo = queue.Queue()
    with open(a.positions) as f:
        for line in f:
            name, position = line.rstrip("\n").split("\t")[:2]
            if name not in done:
                todo.put((name, position))
    out, lock = open(a.out, "a"), threading.Lock()

    def work():
        engine = subprocess.Popen([a.engine], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)

        def go(position, nodes):
            """The finished iterations and the move."""
            engine.stdin.write(f"position {position}\ngo nodes {nodes}\n")
            engine.stdin.flush()
            seen = []
            for line in engine.stdout:
                w = line.split()
                if line.startswith("info depth") and "score" in w and "bound" not in line:
                    s = w.index("score")
                    v = int(w[s + 2])
                    if w[s + 1] == "mate":
                        v = 30000 - v if v > 0 else -30000 - v
                    seen.append(f"{w[2]}:{v}:{w[w.index('nodes') + 1]}")
                elif line.startswith("bestmove"):
                    return seen, w[1]
            raise RuntimeError(f"{a.engine} ended")

        engine.stdin.write(f"setoption name Hash value {a.hash}\n")
        for option in a.options:
            name, value = option.split("=")
            engine.stdin.write(f"setoption name {name} value {value}\n")
        while True:
            try:
                name, position = todo.get_nowait()
            except queue.Empty:
                break
            engine.stdin.write("ucinewgame\n")
            if a.chance:
                go("startpos" + OPENERS[a.chance % len(OPENERS)], 2000 + 1000 * a.chance)
            seen, move = go("fen " + position, a.nodes)
            with lock:
                out.write(f"{name}\t{' '.join(seen)}\t{move}\n")
                out.flush()
        engine.stdin.write("quit\n")
        engine.stdin.close()
        engine.wait()

    threads = [threading.Thread(target=work) for _ in range(a.threads)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()


def compare(a):
    import numpy as np

    def chance(cp):
        return 100 / (1 + np.exp(-np.clip(cp, -1500, 1500) / 85))

    def load(path):
        with open(path) as f:
            rows = (line.split("\t") for line in f if line.endswith("\n"))
            return {r[0]: np.array([x.split(":")[1:3] for x in r[1].split()], float) for r in rows if r[1]}

    new, base, *judges = (load(p) for p in [a.new, a.base, *a.judges])
    names = [n for n in new if n in base and all(n in j for j in judges)]
    truth = chance(np.array([[j[n][-1, 0] for j in judges] for n in names])).mean(1)
    names, truth = [n for n, t in zip(names, truth) if 3 < t < 97], truth[(truth > 3) & (truth < 97)]
    last = int(min(np.median([r[n][-1, 1] for n in names]) for r in (new, base)))
    counts = [a.least << k for k in range(40) if a.least << k <= last]

    def error(rows, nodes):
        read = [rows[n][max(0, np.searchsorted(rows[n][:, 1], nodes, side="right") - 1), 0] for n in names]
        return (chance(np.array(read)) - truth) ** 2

    total = np.zeros(len(names))
    counts.append(1 << 60)  # the last finished iteration
    for nodes in counts:
        e, b = error(new, nodes), error(base, nodes)
        d = 100 * (e - b) / b.mean()
        total += d / len(counts)
        print(f"{f'{nodes:,} nodes' if nodes < 1 << 60 else 'at the end':>16}: {b.mean():6.1f} to {e.mean():6.1f}, {d.mean():+6.1f} +/- {1.96 * d.std() / len(d) ** 0.5:.1f}%")
    print(f"together, {len(names)} positions: {total.mean():+.1f} +/- {1.96 * total.std() / len(total) ** 0.5:.1f}% (95%)")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(required=True)
    r = sub.add_parser("run")
    for name in ("engine", "positions", "out"):
        r.add_argument(name)
    r.add_argument("nodes", type=int)
    r.add_argument("options", nargs="*")
    r.add_argument("--threads", type=int, default=8)
    r.add_argument("--hash", type=int, default=64)
    r.add_argument("--chance", type=int, default=0)
    r.set_defaults(do=run)
    c = sub.add_parser("compare")
    c.add_argument("new")
    c.add_argument("base")
    c.add_argument("judges", nargs="+")
    c.add_argument("--from", dest="least", type=int, default=1 << 16)
    c.set_defaults(do=compare)
    a = p.parse_args()
    a.do(a)


if __name__ == "__main__":
    main()
