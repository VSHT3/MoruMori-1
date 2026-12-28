#!/usr/bin/env python3
"""race_cpu.py DIR LAYOUTS SECONDS CPU,CPU... NODES SIDE SIDE...: processor time a node of several builds on the same stretches of
games, tables carried, for a machine that does not lend its counters. The files are DIR/SIDE-1 ..., the same functions in another
order each. Every round has new processes in a drawn order and fresh copies of the files; it counts only where all have as many
large pages as the first side, which runs twice: it has to read 0 beside itself. Margins by the orders."""
import math, os, random, re, shutil, subprocess, sys, tempfile, threading, time
d, layouts, seconds, cpus, nodes, sides = sys.argv[1], int(sys.argv[2]), float(sys.argv[3]), sys.argv[4].split(","), int(sys.argv[5]), sys.argv[6:]
searches = max(4, 3000000 // nodes)
here = os.path.dirname(os.path.abspath(__file__))
rows = [l.rstrip("\n").split(" moves ") for l in open(os.path.join(here, "speed_games.txt")) if not l.startswith("#")]
until, lock, out = time.time() + seconds, threading.Lock(), []




def run(file, stretch, cpu, copy):
    shutil.copyfile(file, copy)
    os.chmod(copy, 0o755)
    p = subprocess.Popen(["taskset", "-c", cpu, copy], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
    say = lambda l: (p.stdin.write(l + "\n"), p.stdin.flush())
    say("setoption name Hash value 64")
    say("isready")
    while not p.stdout.readline().startswith("readyok"):
        pass
    total = 0
    for position in stretch:
        say(position)
        # The engine adds up its own processor time in threads that end: ask before and after.
        usage = lambda: sum(os_times(p.pid))
        before = usage()
        say(f"go nodes {nodes}")
        while not p.stdout.readline().startswith("bestmove"):
            pass
        say("isready")
        while not p.stdout.readline().startswith("readyok"):
            pass
        total += usage() - before
    huge = int(re.search(r"AnonHugePages:\s+(\d+)", open(f"/proc/{p.pid}/smaps_rollup").read())[1])
    say("quit")
    p.wait()
    return total, huge


def os_times(pid):
    """User and system time of the whole process in clock ticks, ended threads with it."""
    f = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    return int(f[11]), int(f[12])


def lane(cpu, seed):
    rng = random.Random(seed)
    with tempfile.TemporaryDirectory(dir=d) as tmp:
        while time.time() < until:
            fen, moves = rng.choice(rows)
            moves = moves.split()
            start = rng.randrange(0, max(1, len(moves) - 2 * searches))
            stretch = [f"position fen {fen} moves {' '.join(moves[:k])}" if k else f"position fen {fen}" for k in range(start, min(len(moves), start + 2 * searches), 2)]
            layout = rng.randrange(1, layouts + 1)
            order = list(enumerate(sides + [sides[0]]))
            rng.shuffle(order)
            got = {i: run(f"{d}/{side}-{layout}", stretch, cpu, f"{tmp}/engine") for i, side in order}
            with lock:
                out.append((layout, got))


threads = [threading.Thread(target=lane, args=(c, i + int(os.environ.get("SEED", 0)))) for i, c in enumerate(cpus)]
[t.start() for t in threads]
[t.join() for t in threads]


def trimmed(v):
    v, c = sorted(v), len(v) // 10
    v = v[c:len(v) - c] or v
    return sum(v) / len(v)


print(f"{len(out)} rounds, {layouts} orders, {nodes} nodes a search, processors {','.join(cpus)}")
for i, side in list(enumerate(sides + [sides[0]]))[1:]:
    good = [(l, 100 * math.log(g[i][0] / g[0][0])) for l, g in out if abs(g[i][1] - g[0][1]) <= 4096]
    groups = {}
    for l, x in good:
        groups.setdefault(l, []).append(x)
    rng, means = random.Random(1), []
    for _ in range(400):
        means.append(trimmed([x for l in rng.choices(list(groups), k=len(groups)) for x in groups[l]]))
    mid = sum(means) / len(means)
    print(f"  {side:8s} beside {sides[0]}: time a node {trimmed([x for _, x in good]):+.2f} +/- {1.96 * math.sqrt(sum((x - mid) ** 2 for x in means) / len(means)):.2f}%  ({len(good)} rounds with equal large pages)")
