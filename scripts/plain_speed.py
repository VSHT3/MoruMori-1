#!/usr/bin/env python3
"""What the speed column of scripts/factorial.py misses: the tune build is not the engine we ship.

  scripts/plain_speed.py --jobs 4 --cpus 24-31 [--event cpu_atom/instructions/u] [--bins DIR] [--only f_a,f_b | --out-of-play f_c]

The column is the difference in nodes a second that a switch makes on the runners, in the
tune build, where every switch that is drawn costs a load and a branch wherever it is asked.
That is work the finished engine does not do, and it does not weigh on all nodes alike. So a
rule with much code of its own looks cheaper there than it is, and one that turns search nodes
into quiescence looks as if it saved more.

This builds each switch as a constant (the default build, that one line at 1) and lets it and
the tune build with the same switch on search the same positions to the same depth. Both walk
the same tree, node for node (checked), so the instructions of the two differ by the tune
build's own work alone, and hardly any noise is left. What that work costs more or less than with
all switches off is what the column has to be mended by, in percent of the speed. It is
printed as a table and as the line --freed for `factorial.py analyse`, which adds it to
the column of each switch. Instructions stand for time: in three matches they
came within 1.2% of the speed in the games (-1.5 for -1.5, -5.9 for -5.8, -2.2 for -1.0).

Needs Linux with perf and half a minute of one core for each switch.
"""

import argparse
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Queue

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from spsa import parse_cpus  # noqa: E402


def positions(count):
    """One position from each of the recorded games, from the opening to deep in the endgame."""
    games = [line.strip().split(" moves ") for line in open(ROOT / "scripts" / "speed_games.txt") if not line.startswith("#")]
    return [f"{fen} moves {' '.join(moves.split()[:i * 7 % 80 // 2 * 2 + 2])}" for i, (fen, moves) in enumerate(games[:count])]


def build(name, a, bins):
    """The engine with this switch as a constant that is on ('': none; 'tune': the tune build)."""
    out = bins / (name or "plain")
    if out.exists():
        return out
    with tempfile.TemporaryDirectory(dir=bins) as tmp:
        for path in ROOT.iterdir():
            if path.name not in ("src", "target", ".git"):
                (Path(tmp) / path.name).symlink_to(path)
        shutil.copytree(ROOT / "src", Path(tmp) / "src")
        if name not in ("", "tune"):
            params = Path(tmp) / "src/params.rs"
            text, found = re.subn(rf"(\n    {name} = )0, 0, 1;", r"\g<1>1, 0, 1;", params.read_text())
            if found != 1:
                sys.exit(f"{name}: {found} lines in src/params.rs")
            params.write_text(text)
        cmd = ["nice", "-n", "10", "cargo", "build", "--release", "--locked", "--target-dir", f"{tmp}/target"]
        subprocess.run(cmd + ["--features", "tune"] * (name == "tune"), cwd=tmp, check=True, capture_output=True)
        shutil.copy(f"{tmp}/target/release/MoruMori-1", out)
    return out


def count(engine, switch, cpu, a, asked):
    """Nodes and instructions over all positions."""
    with tempfile.NamedTemporaryFile() as said:
        p = subprocess.Popen(["perf", "stat", "-x;", "-e", a.event, "-o", said.name, "taskset", "-c", str(cpu), "nice", "-n", "10", str(engine)],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

        def say(text):
            p.stdin.write(text + "\n")
            p.stdin.flush()
        if switch:
            say(f"setoption name {switch} value 1")
        nodes = []
        for position in asked:
            say(f"ucinewgame\nposition fen {position}\ngo depth {a.depth}")
            last = 0
            for line in p.stdout:
                last = int(m[1]) if (m := re.search(r" nodes (\d+)", line)) else last
                if line.startswith("bestmove"):
                    break
            nodes.append(last)
        say("quit")
        p.stdin.close()
        p.wait()
        counts = [int(line.split(";")[0]) for line in open(said.name) if line[:1].isdigit()]
        if len(counts) != 1 or not nodes:
            sys.exit(f"{engine}: perf counted nothing with {a.event}")
        return nodes, counts[0]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--only", help="these switches, by commas (default: every `f_<name> = 0, 0, 1;` that the tune build has)")
    ap.add_argument("--out-of-play", default="", help="switches to leave out")
    ap.add_argument("--jobs", type=int, default=2)
    ap.add_argument("--cpus", default="0-1", help="for the counting, one run on each")
    ap.add_argument("--depth", type=int, default=13)
    ap.add_argument("--positions", type=int, default=60)
    ap.add_argument("--event", default="instructions:u", help="on a processor with two kinds of cores that of the kind in --cpus")
    ap.add_argument("--bins", help="directory that keeps the builds (default: a temporary one)")
    a = ap.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        bins = Path(a.bins or tmp).resolve()
        bins.mkdir(exist_ok=True)
        tune = build("tune", a, bins)
        said = subprocess.run([tune], input="uci\nquit\n", capture_output=True, text=True).stdout
        names = a.only.split(",") if a.only else re.findall(r"^option name (f_\w+) type spin default 0 min 0 max 1$", said, re.M)
        names = [n for n in names if n not in a.out_of_play.split(",")]
        with ThreadPoolExecutor(a.jobs) as pool:
            engines = list(pool.map(lambda n: build(n, a, bins), ["", *names]))
        asked, free = positions(a.positions), Queue()
        for cpu in parse_cpus(a.cpus):
            free.put(cpu)

        def both(name, engine):
            cpu = free.get()
            try:
                (nodes, plain), (same, tuned) = count(engine, "", cpu, a, asked), count(tune, name, cpu, a, asked)
            finally:
                free.put(cpu)
            if nodes != same:
                sys.exit(f"{name or 'all off'}: the two builds do not search the same tree")
            return math.log(tuned / plain), plain / sum(nodes)
        with ThreadPoolExecutor(free.qsize()) as pool:
            found = list(pool.map(both, ["", *names], engines))
    base, each = found[0]
    mend = {n: 100 * (extra - base) for n, (extra, _) in zip(names, found[1:])}
    print(f"The tune build's own work, all switches off: {100 * math.expm1(base):+.1f}% instructions. What the column of a switch is mended by, percent of the speed;\n"
          "beside it instructions a node of the plain build with it, over those with all off (they hold the other mix of nodes too).")
    for n, value in sorted(mend.items(), key=lambda kv: kv[1]):
        print(f"{n:<28}{value:>+7.2f}{100 * (found[1 + names.index(n)][1] / each - 1):>+9.1f}%")
    print("\n--freed " + ",".join(f"{n}={v:.2f}" for n, v in mend.items()))


if __name__ == "__main__":
    main()
