#!/usr/bin/env python3
"""race_layouts.py DIR A B LAYOUTS SECONDS CPU,CPU... [NODES]: what a node of build B costs beside one of A (the files DIR/A-1 ... with
the functions in another order each), on the same stretch of a game, tables carried.

Every pair has new processes in changing order and fresh copies of both files (a file keeps its place in the page cache, and its luck
with it), the same order of functions by number, and equal large pages, or it does not count. A third side is A once
more: it has to read 0. One lane for each processor."""
import ctypes, math, os, random, re, shutil, subprocess, sys, tempfile, threading, time
d, a, b, layouts, seconds, cpus = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), float(sys.argv[5]), sys.argv[6].split(",")
nodes = int(sys.argv[7]) if len(sys.argv) > 7 else 100000
searches = max(3, 1000000 // nodes)
here = os.path.dirname(os.path.abspath(__file__))
rows = [l.rstrip("\n").split(" moves ") for l in open(os.path.join(here, "speed_games.txt")) if not l.startswith("#")]
until, lock, out = time.time() + seconds, threading.Lock(), []


def run(file, stretch, cpu, copy):
    pmu = "cpu_atom" if int(cpu) >= 16 else "cpu_core"
    shutil.copyfile(file, copy)
    os.chmod(copy, 0o755)
    stat = copy + ".stat"
    # PAGES=none: no large pages for anybody, where memory is too split up to give all of them the same.
    small = (lambda: ctypes.CDLL(None).prctl(41, 1, 0, 0, 0)) if os.environ.get("PAGES") == "none" else None
    p = subprocess.Popen(["taskset", "-c", cpu, "perf", "stat", "-x,", "-e", f"{pmu}/cycles/u,{pmu}/instructions/u", "-o", stat, copy],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1, preexec_fn=small)
    say = lambda l: (p.stdin.write(l + "\n"), p.stdin.flush())
    say("setoption name Hash value 32")
    for position in stretch:
        say(position)
        say(f"go nodes {nodes}")
        for line in p.stdout:
            if line.startswith("bestmove"):
                break
    engine = subprocess.run(["pgrep", "-P", str(p.pid)], capture_output=True, text=True).stdout.split()
    huge = 0
    for pid in engine or [str(p.pid)]:
        try:
            huge = max(huge, int(re.search(r"AnonHugePages:\s+(\d+)", open(f"/proc/{pid}/smaps_rollup").read())[1]))
        except OSError:
            pass
    say("quit")
    p.wait()
    v = [int(l.split(",")[0]) for l in open(stat) if pmu in l]
    return v[0], v[1], huge


def lane(cpu, seed):
    rng = random.Random(seed)
    with tempfile.TemporaryDirectory(dir=d) as tmp:
        while time.time() < until:
            fen, moves = rng.choice(rows)
            moves = moves.split()
            start = rng.randrange(0, max(1, len(moves) - 2 * searches))
            stretch = [f"position fen {fen} moves {' '.join(moves[:k])}" if k else f"position fen {fen}" for k in range(start, min(len(moves), start + 2 * searches), 2)]
            layout = rng.randrange(1, layouts + 1)
            sides = [("a", a), ("b", b), ("c", a)]
            rng.shuffle(sides)
            got = {name: run(f"{d}/{build}-{layout}", stretch, cpu, f"{tmp}/engine") for name, build in sides}
            with lock:
                out.append((layout, got))


threads = [threading.Thread(target=lane, args=(c, i)) for i, c in enumerate(cpus)]
[t.start() for t in threads]
[t.join() for t in threads]
print(f"{len(out)} rounds, {layouts} orders, {nodes} nodes a search, processors {','.join(cpus)}")
for name, what in (("b", f"{b} beside {a}"), ("c", f"{a} beside itself")):
    good = [(l, g) for l, g in out if abs(g[name][2] - g["a"][2]) <= 2048]
    for k, unit in ((0, "cycles"), (1, "instructions")):
        v = sorted(100 * math.log(g[name][k] / g["a"][k]) for _, g in good)
        cut = len(v) // 10
        w = v[cut:len(v) - cut] or v
        m = sum(w) / len(w)
        # The trimmed mean and its margin by drawing the orders of functions anew.
        groups = {}
        for l, g in good:
            groups.setdefault(l, []).append(100 * math.log(g[name][k] / g["a"][k]))
        rng, means = random.Random(1), []
        for _ in range(400):
            s = sorted(x for l in rng.choices(list(groups), k=len(groups)) for x in groups[l])
            c = len(s) // 10
            s = s[c:len(s) - c] or s
            means.append(sum(s) / len(s))
        mid = sum(means) / len(means)
        print(f"  {what:24s} {unit:12s} {m:+.3f} +/- {1.96 * math.sqrt(sum((x - mid) ** 2 for x in means) / len(means)):.3f}%  ({len(good)} rounds with equal large pages)")
