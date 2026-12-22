#!/usr/bin/env python3
"""Tune the network's last layer by games: everything around scripts/spsa.py.

The last layer has, for each of the 8 piece-count buckets, 32 weights and a
bias. The tune build moves them by whole numbers (`head_*` options,
src/nnue_tune.rs). One by one they are poor things to tune: many of the 32
neurons are off or copies of each other, so a bucket has only a handful of
directions in which the output can really change. `basis` finds them: the
principal components of the neurons' activations over positions from our own
self-play, each scaled so that one unit changes the evaluation by 0.1
centipawns (root mean square over the bucket's positions), and the bias.
Directions are uncorrelated over those positions, so equal steps are equal
changes of the evaluation and none repeats another.

    cargo build --release --features tune --target-dir target/tune
    scripts/head.py basis --engine target/tune/release/MoruMori-1 --out data/head.json
    OPENINGS=v4 scripts/spsa.py --engine target/tune/release/MoruMori-1 \\
        --basis data/head.json --nodes 25000 --games 60000 --r-end 0.001 --state data/head-spsa.json
    scripts/head.py export --state data/head-spsa.json --out nets/head.nnue

`export` writes a normal network file (load it with EvalFile or build it in
with MORUMORI_BUNDLE); `check` compares the two builds' evaluations under
random offsets; `forecast` simulates the tuning run and says what it can gain.
"""

import argparse
import glob
import hashlib
import json
import math
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from spsa import expand, fingerprint, schedule  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
DATA = "~/morumori-dg/data/*.bin"
L2 = 32                 # src/nnue_sparse.rs
UNIT = 127 * 1024
UNITS_PER_CP = 10       # a direction's value 10 is 1 cp


class Net:
    """A format 3 file, for its last layer: `last[bucket]` is 32 weights and the bias."""

    def __init__(self, path):
        self.data = bytearray(Path(path).read_bytes())
        word = np.frombuffer(self.data, "<u4", 15, 4).astype(int)
        if self.data[:4] != b"MGNA" or word[0] != 3:
            raise SystemExit(f"{path} is not a format 3 network")
        hidden, inputs, self.buckets = word[1], word[2], word[3] & 0xffff
        l1 = (word[3] >> 16) or 16
        self.cp = word[12] / 1024 / UNIT           # centipawns per activation times weight
        self.scale = int(word[12])
        size = l1 * hidden + 4 * l1 + L2 * 2 * l1 + 4 * L2 + 2 * L2 + 4
        start = 64 + inputs * 768 * hidden + 2 * hidden
        self.at = [start + (b + 1) * size - 4 - 2 * L2 for b in range(self.buckets)]
        self.last = np.array([[*np.frombuffer(self.data, "<i2", L2, at), *np.frombuffer(self.data, "<i4", 1, at + 2 * L2)]
                              for at in self.at], dtype=np.int64)

    def shifted(self, offsets):
        """The file with whole numbers added, given as the tune build's options."""
        last = self.last.copy()
        for option, value in offsets.items():
            m = re.fullmatch(r"head_(\d+)_(?:w(\d+)|b)", option)
            last[int(m[1]), L2 if m[2] is None else int(m[2])] += value
        # The engine's bounds (src/nnue_tune.rs). `basis` keeps well inside them.
        if np.abs(last[:, :L2]).max() > 32767 or np.abs(last[:, L2]).max() >= 1 << 28:
            raise SystemExit("an offset takes a weight out of its range")
        data = bytearray(self.data)
        for at, row in zip(self.at, last):
            data[at: at + 2 * L2] = row[:L2].astype("<i2").tobytes()
            data[at + 2 * L2: at + 2 * L2 + 4] = row[L2:].astype("<i4").tobytes()
        return data


def fen(r):
    """The position of a 32-byte training record (src/datagen.rs)."""
    occ, board, i = int.from_bytes(r[:8], "little"), ["."] * 64, 0
    for sq in range(64):
        if occ >> sq & 1:
            board[sq] = "PNBRQKpnbrqk"[r[8 + i // 2] >> (4 * (i & 1)) & 15]
            i += 1
    rows = ["".join(board[8 * rank: 8 * rank + 8]) for rank in reversed(range(8))]
    return re.sub(r"\.+", lambda m: str(len(m[0])), "/".join(rows)) + (" b" if r[27] & 1 else " w") + " - - 0 1"


def positions(pattern, count, limit, seed):
    """Positions out of our own self-play files, none with a score beyond `limit`."""
    files = sorted(glob.glob(os.path.expanduser(pattern)))
    if not files:
        raise SystemExit(f"no training data at {pattern}")
    maps = [np.memmap(f, np.uint8, "r").reshape(-1, 32) for f in files]
    ends = np.cumsum([len(m) for m in maps])
    rng = np.random.default_rng(seed)
    out = []
    while len(out) < count:
        i = rng.integers(ends[-1])
        k = int(np.searchsorted(ends, i, "right"))
        r = bytes(maps[k][i - ends[k]])
        if abs(int.from_bytes(r[24:26], "little", signed=True)) <= limit:
            out.append(fen(r))
    return out


def ask(engine, fens, commands, options={}, net=None):
    """What the engine prints when given each position and then `commands`."""
    lines = [f"setoption name {k} value {v}" for k, v in options.items()]
    lines += [f"position fen {f}\n{commands}" for f in fens] + ["quit\n"]
    env = dict(os.environ)
    env.pop("MORUMORI_NET", None)
    if net:
        env["MORUMORI_NET"] = str(net)
    return subprocess.run([engine], input="\n".join(lines), capture_output=True, text=True, check=True, env=env).stdout


def evals(text):
    return [int(v) for v in re.findall(r"^network evaluation: (-?\d+) cp", text, re.M)]


def ranges(engine):
    text = subprocess.run([engine], input="uci\nquit\n", capture_output=True, text=True, check=True).stdout
    found = re.findall(r"option name (head_\S+) type spin default 0 min (-?\d+) max (\d+)", text)
    if not found:
        raise SystemExit(f"{engine} has no head_* options; build it with --features tune")
    return {n: min(-int(low), int(high)) for n, low, high in found}


def basis(args):
    net = Net(args.net)
    reach = ranges(args.engine)
    out = ask(args.engine, positions(args.data, args.positions, args.limit, args.seed), "activations\neval")
    rows = np.array([[int(v) for v in line.split()[1:]] for line in out.splitlines() if line.startswith("activations")])
    bucket, direct, x = rows[:, 0], rows[:, 1], rows[:, 2:]
    score = np.array(evals(out))
    # The engine must hold the very network the offsets will be added to.
    total = ((x * net.last[bucket, :L2]).sum(1) + net.last[bucket, L2] + direct) * net.scale
    if not np.array_equal(np.sign(total) * (np.abs(total) // (UNIT << 10)), score):
        raise SystemExit(f"{args.engine} does not evaluate with {args.net}")

    directions = {}
    print(f"{len(rows)} positions; one weight unit is {127 * net.cp:.3f} cp at full activation")
    print(f"{'bucket':>6}{'positions':>11}{'alive':>7}{'step':>7}  standard deviation of each component, cp per 100 weight units")
    for b in range(net.buckets):
        a = x[bucket == b].astype(float)
        if len(a) < args.min_share * len(rows):
            print(f"{b:>6}{len(a):>11}  too few positions: left alone")
            continue
        mean = a.mean(0)
        value, vector = np.linalg.eigh(np.cov(a.T))
        spread = np.sqrt(np.maximum(value[::-1], 0))
        kept = [i for i in range(args.components) if spread[i] * net.cp * 100 >= args.min_spread]
        # Evaluations in the bucket spread over so many cp; a change counts in
        # proportion to that.
        cp = args.step * score[bucket == b].std()
        step = round(cp * UNITS_PER_CP)
        print(f"{b:>6}{len(a):>11}{(a.max(0) > 0).sum():>7}{cp:>7.1f}  "
              + " ".join(f"{s * net.cp * 100:.2f}{'' if i in kept else '-'}" for i, s in enumerate(spread[:10])))
        directions[f"b{b}_bias"] = dict(step=step, offsets={f"head_{b}_b": 1 / (net.cp * UNITS_PER_CP)})
        for i in kept:
            w = vector[:, -1 - i] / (spread[i] * net.cp * UNITS_PER_CP)
            w *= np.sign(w @ net.last[b, :L2]) or 1          # upwards: more of what the layer does
            offsets = {f"head_{b}_w{j}": round(float(w[j]), 4) for j in np.flatnonzero(np.abs(w) > 1e-3)}
            # No change on average: that is the bias's direction.
            offsets[f"head_{b}_b"] = round(float(-w @ mean), 3)
            directions[f"b{b}_{i + 1}"] = dict(step=step, offsets=offsets)
    # With every direction at its limit no option may leave its range.
    worst = {}
    for d in directions.values():
        for option, per_unit in d["offsets"].items():
            worst[option] = worst.get(option, 0) + abs(per_unit)
    for d in directions.values():
        d["max"] = int(min([args.max * d["step"]] + [(reach[o] - 1) / worst[o] for o in d["offsets"]]))
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(json.dumps(dict(engine=fingerprint(args.engine), net=fingerprint(args.net),
                                              directions=directions), indent=1))
    print(f"{len(directions)} directions, limits {min(d['max'] / d['step'] for d in directions.values()):.1f} to "
          f"{max(d['max'] / d['step'] for d in directions.values()):.1f} steps: {args.out}")


def export(args):
    state = json.loads(Path(args.state).read_text())
    base = state["settings"]["basis"]
    if base["net"] != fingerprint(args.net):
        raise SystemExit(f"{args.net} is not the network this run tuned")
    values = {n: round(p["theta"]) for n, p in state["params"].items()}
    offsets = expand(base, values)
    Path(args.out).write_bytes(Net(args.net).shifted(offsets))
    print(f"{args.out}: {len(offsets)} numbers moved, after {state['games']} games")


def check(args):
    rng = np.random.default_rng(args.seed)
    net, reach = Net(args.net), ranges(args.engine)
    fens = positions(args.data, args.positions, 32000, args.seed)
    plain = evals(ask(args.normal, fens, "eval", net=args.net))
    # Small offsets, as tuning makes, and ones anywhere in the range.
    for share in (0.02, 1.0):
        offsets = {n: int(rng.integers(-int(r * share), int(r * share) + 1)) for n, r in reach.items()}
        with tempfile.NamedTemporaryFile(suffix=".nnue") as f:
            f.write(net.shifted(offsets))
            f.flush()
            tuned = evals(ask(args.engine, fens, "eval", offsets))
            normal = evals(ask(args.normal, fens, "eval", net=f.name))
        same = sum(a == b for a, b in zip(tuned, normal))
        moved = sum(a != b for a, b in zip(plain, normal))
        print(f"offsets up to {share:.0%} of the range: {same} of {len(fens)} evaluations equal, "
              f"{moved} differ from the untouched network's")
        if not same == len(fens) == len(tuned) == len(normal):
            raise SystemExit("FAILED")


def forecast(args):
    """Play the tuning run many times on a quadratic Elo surface.

    Moving one direction by one step from its best value costs `--step-elo`;
    the best values are drawn at random and scaled so that reaching all of
    them is worth `gain`. A pair's wins minus losses has variance --pair-var.
    """
    rng = np.random.default_rng(args.seed)
    n_pairs, runs = args.games // 2, args.runs
    print(f"{args.directions} directions, {args.games} games, a step costs {args.step_elo} Elo; "
          "mean and standard deviation of the Elo gained")
    print("r_end     " + "".join(f"{'available ' + format(g, 'g'):>16}" for g in args.gain))
    for r_end in args.r_end:
        cells = []
        for gain in args.gain:
            best = rng.normal(size=(runs, args.directions))
            best *= np.sqrt(gain / (args.step_elo * (best ** 2).sum(1, keepdims=True)))
            # As spsa.py sets a and c, with c_end = 1 step.
            a, c = r_end * (1.1 * n_pairs) ** 0.602, n_pairs ** 0.101
            x = np.zeros_like(best)
            for k in range(0, n_pairs, args.pairs):
                c_k, move = schedule(n_pairs, k, a, c)
                sign = rng.integers(0, 2, size=x.shape) * 2.0 - 1
                elo = -4 * args.step_elo * c_k * (sign * (x - best)).sum(1)
                result = (args.pairs * elo * math.log(10) / 400
                          + rng.normal(size=runs) * math.sqrt(args.pairs * args.pair_var))
                x += move * result[:, None] * sign
            won = gain - args.step_elo * ((x - best) ** 2).sum(1)
            cells.append(f"{won.mean():>+9.1f} ({won.std():.1f})")
        print(f"{r_end:<10g}" + "".join(f"{c:>16}" for c in cells))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="command", required=True)

    def command(run, text, *options):
        p = sub.add_parser(run.__name__, help=text)
        p.set_defaults(run=run)
        shared = {"--engine": dict(default="target/tune/release/MoruMori-1", help="tune build"),
                  "--net": dict(default=str(ROOT / "nets/MoruMori-1.nnue"), help="the network inside it"),
                  "--data": dict(default=DATA, help="our own training data"),
                  "--positions": dict(type=int, default=20000), "--seed": dict(type=int, default=1)}
        for o in options:
            p.add_argument(o, **shared[o])
        return p

    p = command(basis, "find the directions to tune", "--engine", "--net", "--data", "--positions", "--seed")
    p.add_argument("--components", type=int, default=4, help="most principal components per bucket")
    p.add_argument("--min-spread", type=float, default=1.0,
                   help="leave out components that 100 weight units change by less than this many cp")
    p.add_argument("--limit", type=int, default=600, help="only positions scored within this many centipawns")
    p.add_argument("--min-share", type=float, default=0.06, help="leave out buckets with a smaller share of the positions")
    p.add_argument("--step", type=float, default=0.05,
                   help="final perturbation of each direction, as a share of the spread of the bucket's evaluations")
    p.add_argument("--max", type=int, default=6, help="furthest a direction may go, in steps")
    p.add_argument("--out", default="data/head.json")
    p = command(export, "write the tuned network", "--net")
    p.add_argument("--state", required=True, help="state file of scripts/spsa.py")
    p.add_argument("--out", required=True)
    p = command(check, "tune build with offsets against the exported network", "--engine", "--net", "--data", "--positions", "--seed")
    p.add_argument("--normal", default="target/release/MoruMori-1", help="normal build")
    p = command(forecast, "simulate a run", "--seed")
    p.add_argument("--games", type=int, default=100000)
    p.add_argument("--pairs", type=int, default=2)
    p.add_argument("--directions", type=int, default=36)
    p.add_argument("--step-elo", type=float, default=1.0)
    p.add_argument("--pair-var", type=float, default=1.0)
    p.add_argument("--gain", type=float, nargs="+", default=[0, 5, 10, 20])
    p.add_argument("--r-end", type=float, nargs="+", default=[0.0005, 0.001, 0.002, 0.004, 0.008])
    p.add_argument("--runs", type=int, default=200)
    args = ap.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
