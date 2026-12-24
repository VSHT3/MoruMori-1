"""match.py NODES GAMES SEED OUT "opts of new" ["opts of base"]
Paired games of the tune build against itself on this job's share of a
shuffled book. Afterwards: match.py tally LOG... (games in pairs)."""
import json, math, os, random, re, subprocess, sys

def tally(files):
    c = [0] * 5
    for f in files:
        for i, x in enumerate(json.load(open(f))):
            c[i] += x
    n = sum(c)
    mean = sum(i * x for i, x in enumerate(c)) / n / 4
    var = sum(x * (i / 4 - mean) ** 2 for i, x in enumerate(c)) / n
    e = lambda s: -400 * math.log10(1 / s - 1)
    d = 1.96 * math.sqrt(var / n)
    print(f"{2 * n} games, {e(mean):+.1f} Elo [{e(mean - d):+.1f}, {e(mean + d):+.1f}], pairs {c}, normalised {(mean - .5) / math.sqrt(2 * var) * 800 / math.log(10):+.1f}")

if sys.argv[1] == "tally":
    tally(sys.argv[2:])
    sys.exit()
nodes, games, seed, out = int(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
new, base = sys.argv[5].split(), (sys.argv[6] if len(sys.argv) > 6 else "").split()
job, jobs = int(os.environ.get("JOB", 0)), int(os.environ.get("JOBS", 1))
book = open("books/MoruMori-v4.epd").read().split("\n")
book = [l for l in book if l]
random.Random(seed).shuffle(book)
pairs = games // 2 // jobs
open("/tmp/book.epd", "w").write("\n".join(book[job * pairs:(job + 1) * pairs]) + "\n")
opt = lambda o: ["option." + x for x in o]
E = "target/tune/release/MoruMori-1"
pgn = f"/tmp/{os.path.basename(out)}.pgn"
cmd = [os.environ.get("FASTCHESS", "./fastchess"), "-engine", f"cmd={E}", "name=new", *opt(new), "-engine", f"cmd={E}", "name=base", *opt(base),
       "-each", f"nodes={nodes}", "tc=inf", "option.Hash=32", "option.Threads=1",
       "-openings", "file=/tmp/book.epd", "format=epd", "order=sequential", "-games", "2", "-rounds", str(pairs), "-repeat",
       "-resign", "movecount=3", "score=600", "-draw", "movenumber=34", "movecount=8", "score=20",
       "-concurrency", "4", "-recover", "-ratinginterval", "500", "-scoreinterval", "100000", "-pgnout", f"file={pgn}", "append=false"]
r = subprocess.run(cmd, capture_output=True, text=True)
print("\n".join(r.stdout.strip().split("\n")[-12:]))
print(len(re.findall("illegal|disconnect|stall|loses on time", r.stdout)), "faults")
rounds = {}
for g in open(pgn).read().split("[Event ")[1:]:
    t = dict(re.findall(r'\[(\w+) "([^"]*)"\]', g))
    s = {"1-0": 2, "0-1": 0, "1/2-1/2": 1}.get(t["Result"])
    if s is None:
        continue
    k = t["Round"].split(".")[0]
    rounds.setdefault(k, []).append(s if t["White"] == "new" else 2 - s)
c = [0] * 5
for v in rounds.values():
    if len(v) == 2:
        c[sum(v)] += 1
json.dump(c, open(out + ".json", "w"))
tally([out + ".json"])
