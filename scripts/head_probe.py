#!/usr/bin/env python3
"""How far one tuning step of the network's last layer moves the evaluation.

    scripts/head_probe.py --engine target/tune/release/MoruMori-1 [--games 40] [--nodes 3000]

Plays short games of the engine against itself from our opening book (the
fixed node count, so it takes seconds), keeps every position not in check,
and then, for every `l3w_*` / `l3b_*` option of the tune build, sets it to
+step (the step the engine reports to `scripts/spsa.py`), evaluates the
positions of that option's output bucket, and puts it back. It prints, per
output bucket, the mean change of the evaluation per step (centipawns, over
the bucket's positions) and how many positions the bucket has, and the
change when every option moves by a random +-step at once, as a tuning run's
perturbation does at its end.
"""
import argparse
import random
import statistics
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


class Engine:
    def __init__(self, path):
        self.p = subprocess.Popen([path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        self.send("uci")
        self.options = self.until("uciok")

    def send(self, line):
        self.p.stdin.write(line + "\n")
        self.p.stdin.flush()

    def until(self, prefix):
        lines = []
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise SystemExit("engine exited")
            line = line.strip()
            lines.append(line)
            if line.startswith(prefix):
                return lines

    def fen(self):
        self.send("d")
        return next(l for l in self.until("key ") if l.startswith("fen "))[4:]

    def evals(self, fens):
        for fen in fens:
            self.send(f"position fen {fen}")
            self.send("eval")
        self.send("isready")
        out = self.until("readyok")
        return [int(l.split()[2]) for l in out if l.startswith("network evaluation")]


def pieces(fen):
    return sum(c.isalpha() for c in fen.split()[0])


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=str(ROOT / "target/tune/release/MoruMori-1"))
    ap.add_argument("--book", default=str(ROOT / "data/MoruMori-v1.epd"))
    ap.add_argument("--games", type=int, default=40)
    ap.add_argument("--nodes", type=int, default=3000)
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()
    rng = random.Random(args.seed)

    e = Engine(args.engine)
    steps, buckets = {}, {}
    for line in e.options:
        if line.startswith("info string spsa l3"):
            name, step = line.split()[3], float(line.split()[5])
            steps[name] = step
            buckets.setdefault(int(name.split("_")[1]), []).append(name)
    if not steps:
        raise SystemExit("no l3 options: build with --features tune and a format 3 network")
    book = [l.strip() for l in open(args.book) if l.strip()]

    # Positions of short self-play games, not in check (no static evaluation there).
    fens = []
    for g in range(args.games):
        start = " ".join(rng.choice(book).split()[:4]) + " 0 1"
        moves = []
        for _ in range(300):
            e.send(f"position fen {start}" + (" moves " + " ".join(moves) if moves else ""))
            e.send(f"go nodes {args.nodes}")
            out = e.until("bestmove")
            best = out[-1].split()[1]
            if best in ("(none)", "0000"):
                break
            score = next((l for l in reversed(out) if " score " in l), "")
            fen = e.fen()
            fens.append(fen)
            moves.append(best)
            if " mate " in score:
                break
    # `eval` gives no network evaluation in check: keep the others, one by one.
    quiet = []
    for f in fens:
        e.send(f"position fen {f}")
        e.send("eval")
        e.send("isready")
        out = e.until("readyok")
        if any(l.startswith("network evaluation") for l in out):
            quiet.append(f)
    by_bucket = {}
    for f in quiet:
        by_bucket.setdefault(min(7, max(0, pieces(f) - 2) // 4), []).append(f)
    base = {b: e.evals(fs) for b, fs in by_bucket.items()}
    print(f"{len(quiet)} positions from {args.games} games at {args.nodes} nodes; per bucket: "
          + ", ".join(f"{b}: {len(fs)}" for b, fs in sorted(by_bucket.items())))

    print(f"\n{'bucket':>6} {'positions':>9} {'weight step':>11} {'cp per weight step':>19} {'bias step':>9} {'cp per bias step':>16}")
    for b in sorted(buckets):
        fs = by_bucket.get(b, [])
        if not fs:
            continue
        per_w = []
        for name in buckets[b]:
            e.send(f"setoption name {name} value {round(steps[name])}")
            moved = e.evals(fs)
            e.send(f"setoption name {name} value 0")
            per = statistics.fmean(abs(x - y) for x, y in zip(moved, base[b]))
            (per_w if name.startswith("l3w") else []).append(per)
            if name.startswith("l3b"):
                bias = per
        wstep = round(steps[f"l3w_{b}_0"])
        print(f"{b:>6} {len(fs):>9} {wstep:>11} {statistics.fmean(per_w):>19.2f} {round(steps[f'l3b_{b}']):>9} {bias:>16.2f}")

    # All options at a random +-step together, as at the end of a tuning run.
    changes = []
    for rep in range(4):
        for name in steps:
            e.send(f"setoption name {name} value {rng.choice((-1, 1)) * round(steps[name])}")
        for b, fs in by_bucket.items():
            changes += [x - y for x, y in zip(e.evals(fs), base[b])]
    for name in steps:
        e.send(f"setoption name {name} value 0")
    rms = statistics.fmean(c * c for c in changes) ** 0.5
    print(f"\nevery option at a random +-step: mean |change| {statistics.fmean(abs(c) for c in changes):.1f} cp, rms {rms:.1f} cp")
    e.send("quit")


if __name__ == "__main__":
    main()
