#!/usr/bin/env python3
"""grade.py ruler.jsonl CPULIST NAME=CMD[@EvalFile] ... : how well each build's evaluation (depth 1: the static
evaluation after its own quiescence search) agrees with the ruler. Printed per net: positions; the error in winning
chances at the net's best scale and the rank correlation over |ruler| <= 400; then the rank correlation in four parts:
quiet and full (|ruler| <= 100, 24+ pieces), 24+ pieces, 13-23, 12 or fewer. Lower error and higher rank are better.
Measurement only: a screen for which nets get games; games between our own builds decide."""
import json, math, os, sys, threading
import chess, chess.engine
recs = [json.loads(l) for l in open(sys.argv[1]) if l.strip()]
recs = [r for r in recs if abs(r["root"][0]) <= 400][: int(os.environ.get("N", "1000000"))]
LIMIT = chess.engine.Limit(nodes=int(os.environ["NODES"])) if os.environ.get("NODES") else chess.engine.Limit(depth=1)
cpus = [int(c) for c in sys.argv[2].split(",")]
sig = lambda x: 1 / (1 + math.exp(-max(-40, min(40, x))))
def ranks(v):
    o = sorted(range(len(v)), key=v.__getitem__); r = [0.0] * len(v); i = 0
    while i < len(o):
        j = i
        while j + 1 < len(o) and v[o[j + 1]] == v[o[i]]:
            j += 1
        for k in range(i, j + 1):
            r[o[k]] = (i + j) / 2
        i = j + 1
    return r
def spearman(x, y):
    if len(x) < 3:
        return float("nan")
    a, b = ranks(x), ranks(y); ma, mb = sum(a) / len(a), sum(b) / len(b)
    num = sum((p - ma) * (q - mb) for p, q in zip(a, b)); den = math.sqrt(sum((p - ma) ** 2 for p in a) * sum((q - mb) ** 2 for q in b))
    return num / den if den else float("nan")
def wp_err(xs, ys):
    return min(sum(abs(sig(x / k) - sig(y / 250)) for x, y in zip(xs, ys)) / len(xs) for k in (60, 80, 100, 125, 150, 175, 200, 250, 300, 400, 500, 650, 800))
def run(spec):
    name, cmd = spec.split("=", 1); cmd, _, net = cmd.partition("@")
    xs = [None] * len(recs); it = iter(range(len(recs))); lock = threading.Lock(); err = []
    def work(cpu):
        try:
            e = chess.engine.SimpleEngine.popen_uci(["taskset", "-c", str(cpu), os.path.abspath(cmd)], timeout=60)
            if net:
                e.configure({"EvalFile": os.path.abspath(net)})
            while True:
                with lock:
                    i = next(it, None)
                if i is None:
                    break
                b = chess.Board(recs[i]["fen"])
                xs[i] = e.analyse(b, LIMIT, game=object())["score"].pov(b.turn).score(mate_score=30000)
            e.quit()
        except Exception as ex:
            err.append(f"{type(ex).__name__} {ex}")
    ts = [threading.Thread(target=work, args=(c,)) for c in cpus]
    [t.start() for t in ts]; [t.join() for t in ts]
    if err or any(x is None for x in xs):
        return f"{name:24s} failed: {err[:1]}"
    ys = [r["root"][0] for r in recs]
    def part(f):
        idx = [i for i, r in enumerate(recs) if f(r)]
        return spearman([xs[i] for i in idx], [ys[i] for i in idx]), len(idx)
    q, nq = part(lambda r: abs(r["root"][0]) <= 100 and r["pc"] >= 24)
    return (f"{name:24s} {len(recs):6d} {100 * wp_err(xs, ys):8.3f} {spearman(xs, ys):7.4f}   {q:6.3f} ({nq})  "
            f"{part(lambda r: r['pc'] >= 24)[0]:6.3f} {part(lambda r: 13 <= r['pc'] <= 23)[0]:6.3f} {part(lambda r: r['pc'] <= 12)[0]:6.3f}")
print(f"{'net':24s} {'n':>6s} {'wp err %':>8s} {'rank':>7s}   {'quiet, full':>13s}  {'24+':>6s} {'13-23':>6s} {'<=12':>6s}")
for spec in sys.argv[3:]:
    print(run(spec), flush=True)
