#!/usr/bin/env python3
"""prove.py SWITCHED PLAIN[,PLAIN...] name,name,... [POSITIONS]: is each plain build the switched one with exactly these switches on?

Both builds get the same UCI sessions; everything they print is compared line by line, without nps and time:
depth, seldepth, nodes, score, hash use and line of every iteration, and the move.
  bench      the bench
  carried    every position at depth 12, tables kept from one to the next
  fresh      a third of them after ucinewgame, depth 11
  lines      a third of them with 4 lines, depth 9, then 1 line again
  game       whole games move by move on the node clock, as a match plays them (what goes from move to move)
SWITCHED is a tune build, or a normal one when the list is '-'. POSITIONS has a
FEN and the moves after it on each line, between them a tab (prove_positions.txt).
JOBS=n plays n sessions at a time; KEEP=dir keeps what was played there, so that
a stopped proof goes on where it was."""
import hashlib, json, os, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
KEEP = os.environ.get("KEEP")


def sessions(rows):
    pos = lambda f, m: f"position fen {f}" + (" moves " + " ".join(m) if m else "")
    P = [(l.split("\t")[0], l.rstrip("\n").split("\t")[1].split()) for l in rows]
    yield "bench", ["bench"]
    yield "carried", [x for f, m in P for x in (pos(f, m), "go depth 12")]
    yield "fresh", [x for f, m in P[::3] for x in ("ucinewgame", pos(f, m), "go depth 11")]
    yield "lines", ["setoption name MultiPV value 4"] + [x for f, m in P[1::3] for x in (pos(f, m), "go depth 9")] + ["setoption name MultiPV value 1"] + [x for f, m in P[2::15] for x in (pos(f, m), "go depth 11")]
    game = ["setoption name NodeTime value 1000"]
    for f, m in [p for p in P if len(p[1]) >= 40][:12]:
        game.append("ucinewgame")
        for k in range(len(m) % 2, len(m), 2):
            t = max(300, 2500 - 25 * k); game += [pos(f, m[:k]), f"go wtime {t} btime {t} winc 60 binc 60"]
    yield "game", game


def play(eng, setup, cmds):
    if not KEEP: return play_now(eng, setup, cmds)
    key = hashlib.sha256(open(eng, "rb").read() + json.dumps([setup, cmds]).encode()).hexdigest()[:24]
    kept = os.path.join(KEEP, key)
    if os.path.exists(kept): return json.load(open(kept))
    out = play_now(eng, setup, cmds)
    if not (out and out[-1].startswith("!!")):
        os.makedirs(os.path.dirname(kept), exist_ok=True); json.dump(out, open(kept + ".tmp", "w")); os.replace(kept + ".tmp", kept)
    return out


def play_now(eng, setup, cmds):
    p = subprocess.Popen(["nice", "-n", "5", eng], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
    out, send = [], lambda c: (p.stdin.write(c + "\n"), p.stdin.flush())
    try:
        for c in setup: send(c)
        for c in cmds:
            send(c)
            if c.startswith("go"):
                while True:
                    l = p.stdout.readline()
                    if not l: raise RuntimeError("engine gone after " + c + ": " + p.stderr.read()[-400:])
                    out.append(clean(l))
                    if l.startswith("bestmove"): break
            elif c == "bench":
                while True:
                    l = p.stdout.readline()
                    if not l: raise RuntimeError("engine gone in bench: " + p.stderr.read()[-400:])
                    m = re.match(r"(\d+) nodes \d+ nps", l)
                    if m: out.append(m[1]); break
        send("quit"); p.wait(20)
    except (RuntimeError, BrokenPipeError) as e: out.append(f"!! {e}")
    finally: p.kill()
    return out


clean = lambda l: re.sub(r" (nps|time) \d+", "", l.strip())


def prove(switched, plains, on, rows, jobs=int(os.environ.get("JOBS", 1))):
    setup = [f"setoption name {x} value 1" for x in on]; bad = {p: 0 for p in plains}; text = []
    with ThreadPoolExecutor(jobs) as ex:
        S = [(name, cmds, ex.submit(play, switched, setup, cmds), [(p, ex.submit(play, p, [], cmds)) for p in plains]) for name, cmds in sessions(rows) if os.environ.get("ONLY", name) == name]
        for name, cmds, a, bs in S:
            a = a.result(); n = sum(c.startswith("go") for c in cmds)
            nodes = sum(int(m[1]) for x, y in zip(a, a[1:] + ["bestmove"]) if y.startswith("bestmove") and (m := re.search(r" nodes (\d+)", x)))
            print(name, "played by the reference", file=sys.stderr, flush=True)
            text.append(f"{name}: " + (f"{a[0]} nodes" if name == "bench" else f"{n} searches, {len(a)} lines, {nodes} nodes") + ("  ENGINE DIED " + a[-1] if a[-1].startswith("!!") else ""))
            for p, b in bs:
                b = b.result(); diff = [i for i in range(max(len(a), len(b))) if i >= len(a) or i >= len(b) or a[i] != b[i]]
                bad[p] += bool(diff) or a[-1].startswith("!!")
                text.append("   " + p + ": " + ("all equal" if not diff else f"{len(diff)} DIFFERENT, first at line {diff[0]}:\n      {a[diff[0]] if diff[0] < len(a) else None}\n      {b[diff[0]] if diff[0] < len(b) else None}"))
    return bad, "\n".join(text)


if __name__ == "__main__":
    on = [x for x in sys.argv[3].split(",") if x and x != "-"]
    bad, text = prove(sys.argv[1], sys.argv[2].split(","), on, open(sys.argv[4] if len(sys.argv) > 4 else __file__.rsplit("/", 1)[0] + "/prove_positions.txt").readlines())
    print(text)
    for p, n in bad.items(): print("NOT EQUAL" if n else "PROVED", p)
    sys.exit(any(bad.values()))
