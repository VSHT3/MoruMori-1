#!/usr/bin/env python3
"""A quarter of an hour of short games that finds some of the losers among up to about 50 new search rules.

A sieve with large holes. Of 85 rules with worths from long rounds it marked seven: six had lost 3 Elo or more
there, the seventh 2.8. Seventeen other such losers passed, three of them at -9.6 to -14.8 (EXPERIMENTS.md, "Twelve
minutes of short games as an exam for search rules"). It never says that a rule is good.

  scripts/rule_exam.py send --ref BRANCH --rules f_a,f_b [--minutes 12] [--machines 20] [--dry]   on a lane; prints the run
  scripts/rule_exam.py play --engine target/tune/release/MoruMori-1 --rules f_a,f_b --out data/exam.jsonl
      [--minutes 60] [--cpus 20-31]                                                              here
  scripts/rule_exam.py read RUN_ID|data/exam.jsonl [MORE ...] [--rounds FILE]
  scripts/rule_exam.py check

`--rules` names switches of a build with `--features tune` (options that are 0 or 1), or a file with one name
a line. Every pair of games gives each rule to one side by lot and takes it from the other, both play a fixed
number of nodes a move with their tables kept, and least squares gives every rule its worth: all rules
share all games, so fifty cost no more than one. `send` puts the rules and this script on top of BRANCH in a
throwaway branch bench/rule-exam-... and starts the tuner's workflow with it; ask before you take a lane.
`--rounds` (lines of name, Elo, one standard error) sets the reading beside worths that are known.
"""

import argparse
import json
import math
import os
import random
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import spsa  # noqa: E402
from gha_match import speeds_in  # noqa: E402

BOOK = "MoruMori-v5"
# Elo per point of wins - losses of a pair, near level.
PAIR_ELO = 400 / math.log(10)


class Pairs(spsa.Tuner):
    """spsa.py's workers: every rule on for one side and off for the other, whatever its default."""

    def __init__(self, args, names, book_lines, out):
        self.args, self.names, self.book_lines, self.out = args, names, book_lines, out
        self.lock, self.stop = threading.Lock(), threading.Event()
        self.claimed, self.done, self.procs, self.error = 0, 0, set(), None

    def next_point(self):
        with self.lock:
            if self.stop.is_set() or time.time() > self.args.end:
                return None
            k = self.claimed
            self.claimed += 1
        rng = random.Random(f"{self.args.seed}:{k}")
        plus = {n: rng.randrange(2) for n in self.names}
        return {"k": k, "opening": rng.randrange(self.book_lines) + 1, "plus": plus, "minus": {n: 1 - v for n, v in plus.items()}}

    def apply(self, point, wins, losses, draws, odd):
        # Nodes and seconds of both sides, over both games.
        pgn = Path(f"{self.args.pgn}-{threading.current_thread().name}.pgn")
        games = [plus + minus for _, (plus, minus) in speeds_in(pgn.read_text(), "plus")]
        pgn.unlink()
        row = [point["k"], point["opening"], *("".join(map(str, point[side].values())) for side in ("plus", "minus")),
               wins, losses, draws, odd, [round(sum(v), 3) for v in zip(*games)]]
        with self.lock:
            self.out.write(json.dumps(row) + "\n")
            self.out.flush()
            self.done += 1
            for line in odd:
                print("warning: " + line, file=sys.stderr, flush=True)


def rules(given):
    text = Path(given).read_text() if Path(given).is_file() else given.replace(",", "\n")
    return [line.split("#")[0].split()[0] for line in text.splitlines() if line.split("#")[0].strip()]


def play(a):
    engine = str(Path(a.engine).resolve())
    options = spsa.engine_params(engine)[0]
    names = rules(a.rules)
    wrong = [n for n in names if n not in options or list(options[n].values())[1:] != [0, 1]]
    if wrong or len(set(names)) != len(names) or not names:
        sys.exit(f"{engine}: not a switch of this build, or named twice: {wrong or names}")
    book = subprocess.check_output(["bash", str(spsa.ROOT / "scripts" / "openings.sh"), engine], text=True,
                                   env={"OPENINGS": "v5", **os.environ}).strip()
    args = argparse.Namespace(pairs=1, end=time.time() + 60 * a.minutes, seed=a.seed, nodes=a.nodes, hash=a.hash, nice=a.nice, pgn=a.out, fixed={})
    cpus = spsa.parse_cpus(a.cpus) or [None] * (os.cpu_count() or 1)
    host = spsa.Host("local", engine, book, cpus)
    out = open(a.out, "x")
    out.write(json.dumps(dict(names=names, nodes=a.nodes, seed=a.seed, book=spsa.fingerprint(book), engine=spsa.fingerprint(engine))) + "\n")
    out.flush()
    with open(book) as lines:
        pairs = Pairs(args, names, sum(1 for line in lines if line.strip()), out)
    signal.signal(signal.SIGTERM, pairs.told)
    print(f"{len(names)} rules, {a.nodes} nodes a move, {len(cpus)} workers, {a.minutes:g} minutes", flush=True)
    threads = [threading.Thread(target=pairs.worker, args=(host, cpu, i), name=str(i), daemon=True) for i, cpu in enumerate(cpus)]
    for t in threads:
        t.start()
    while any(t.is_alive() for t in threads):
        for t in threads:
            t.join(0.5)
    out.close()
    if pairs.error:
        sys.exit(f"stopped: {pairs.error}")
    print(f"{pairs.done} pairs played")
    if a.table:
        read([a.out])


# What stands in for factorial.py in the throwaway branch: the workflow of the tuner calls that.
CHAIN = '''#!/usr/bin/env python3
import argparse, sys, rule_exam
p = argparse.ArgumentParser()
p.add_argument("run")
for n in ("engine", "tc", "node-time", "hash", "flip", "seed", "cpus", "nice", "out"):
    p.add_argument("--" + n)
a = p.parse_args()
rule_exam.play(argparse.Namespace(engine=a.engine, rules=str(rule_exam.spsa.ROOT / "exam-rules.txt"), out=a.out, minutes=1e6,
                                  nodes=NODES, cpus=a.cpus, hash=int(a.hash), nice=int(a.nice), seed=int(a.seed), table=False))
'''


def send(a):
    def git(*args, text=None, **env):
        return subprocess.run(["git", "-C", str(spsa.ROOT), *args], input=text, text=True, check=True,
                              stdout=subprocess.PIPE, env={**os.environ, **env}).stdout.strip()

    base = git("rev-parse", a.ref + "^{commit}")
    names = rules(a.rules)
    known = dict(re.findall(r"^\s*(f_\w+)\s*=\s*[01], (0, 1);", git("show", base + ":src/params.rs"), re.M))
    if not names or len(set(names)) != len(names) or set(names) - set(known):
        sys.exit(f"not a switch of {a.ref}, or named twice: {sorted(set(names) - set(known)) or names}")
    here = Path(__file__).resolve().parent
    files = {"exam-rules.txt": "\n".join(names) + "\n", "scripts/factorial.py": CHAIN.replace("NODES", str(a.nodes)),
             **{f"scripts/{n}": (here / n).read_text() for n in ("rule_exam.py", "spsa.py", "gha_match.py", "openings.sh")}}
    with tempfile.TemporaryDirectory() as folder:
        index = {"GIT_INDEX_FILE": folder + "/index"}
        git("read-tree", base, **index)
        for path, text in files.items():
            blob = git("hash-object", "-w", "--stdin", text=text)
            git("update-index", "--add", "--cacheinfo", f"{'100755' if path.startswith('scripts') else '100644'},{blob},{path}", **index)
        commit = git("commit-tree", git("write-tree", **index), "-p", base, "-m", "Throwaway: short games for the rule exam")
    print(f"{len(names)} rules on {base[:9]}, throwaway commit {commit}")
    if a.dry:
        return
    git("push", "-q", "origin", f"{commit}:refs/heads/bench/rule-exam-{commit[:7]}")
    subprocess.run([sys.executable, str(here / "gha_spsa.py"), "dispatch", "--name", f"rule-exam-{commit[:7]}", "--ref", commit, "--chains", str(a.machines),
                    "--minutes", str(a.minutes), "--hash", str(a.hash), "--flip", "1", "--book", BOOK], check=True)


def chains(source):
    """The files of a run on GitHub, or the file itself."""
    if Path(source).is_file():
        return [source]
    folder = tempfile.mkdtemp(prefix="rule-exam-")
    subprocess.run(["gh", "run", "download", source, "-D", folder], check=True, cwd=spsa.ROOT)
    return sorted(map(str, Path(folder).glob("*/factorial.jsonl"))) or sys.exit(f"{source}: no games")


def fit(x, y):
    """Least squares through the origin: worths and their errors."""
    import numpy as np

    g = np.linalg.inv(x.T @ x)
    b = g @ x.T @ y
    left = y - x @ b
    return b, np.sqrt(np.diag(g) * (left @ left) / (len(y) - x.shape[1]))


# What a short worth says of the long one (EXPERIMENTS.md, "An exam for search rules"): long worths are drawn from
# a narrow and a wide bell (share, spread) around CENTRE, as the third round of December 2026 found them, and the short
# worth is KEPT times the long one, off by LOOSE however many games are played. Fitted to 50 rules of that round
# at 50,000 nodes (KEPT 0.5 to 0.9, LOOSE 2 to 3.5 fit about as well).
CENTRE, BELLS = -0.4, ((0.82, 0.41), (0.18, 5.2))
KEPT, LOOSE = 0.7, 2.5
# Below this short worth, at a noise of about 2.2 Elo (one standard error), none of 51 rules above -1.5 in the long rounds was marked.
MARK = -6


def beliefs(short, error, kept=KEPT, loose=LOOSE):
    """The long worth that a short reading leaves likely, and the chance that the rule loses 3 Elo or more there."""
    parts = []
    for share, spread in BELLS:
        noise = error**2 + loose**2
        v = kept**2 * spread**2 + noise
        gain = kept * spread**2 / v
        mean, sd = CENTRE + gain * (short - kept * CENTRE), math.sqrt(spread**2 * noise / v)
        parts.append((share * math.exp(-((short - kept * CENTRE) ** 2) / (2 * v)) / math.sqrt(v), mean, sd))
    total = sum(p[0] for p in parts)
    return (sum(w * m for w, m, _ in parts) / total,
            sum(w * 0.5 * math.erfc((m + 3) / (s * math.sqrt(2))) for w, m, s in parts) / total)


def read(sources, rounds=None):
    import numpy as np

    names, x, y, speed, timed, nodes = None, [], [], [], [], None
    for file in (f for s in sources for f in chains(s)):
        head, *rows = (json.loads(line) for line in open(file) if line.endswith("\n"))
        if names not in (None, head["names"]) or nodes not in (None, head["nodes"]):
            sys.exit(f"{file}: other rules or another number of nodes")
        names, nodes = head["names"], head["nodes"]
        for _, _, plus, minus, wins, losses, _, _, spent in rows:
            x.append([int(a) - int(b) for a, b in zip(plus, minus)])
            y.append(wins - losses)
            if spent:  # not after two very short games
                n1, s1, n2, s2 = spent
                timed.append(x[-1])
                speed.append(100 * math.log(n1 / s1 / (n2 / s2)))
    if len(y) < 2 * len(names) + 10:
        sys.exit(f"{len(y)} pairs are too few for {len(names)} rules")
    x, y = np.array(x, float), np.array(y, float)
    b, e = fit(x, y)
    b, e = b * PAIR_ELO, e * PAIR_ELO
    fast, wide = fit(np.array(timed, float), np.array(speed))
    print(f"{len(y)} pairs at {nodes} nodes a move; margins 95%. \"Loses\": chance of -3 Elo or worse in a round at 20+0.2.\n")
    print(f"{'rule':28s}{'short games':>15s}{'likely long':>13s}{'loses':>8s}{'speed':>18s}")
    for i in np.argsort(b):
        long, loses = beliefs(b[i], e[i])
        mark = "  leave it out" if b[i] < MARK else ""
        print(f"{names[i]:28s}{b[i]:+7.1f} +/-{1.96 * e[i]:4.1f}{long:+13.1f}{100 * loses:7.0f}%{fast[i]:+9.2f} +/-{1.96 * wide[i]:4.2f}%{mark}")
    if rounds:
        beside(names, b, e, rounds)
    print("\nNot seen: rules of the clock, rules that act in long searches only, and gains under the margin. A rule that is"
          "\nnot marked has not passed; it has only not been caught. The price in speed is not taken off.")


def beside(names, b, e, file):
    """The short worths against worths from rounds, which have a noise of their own."""
    import numpy as np

    long = {w[0]: (float(w[1]), float(w[2])) for w in map(str.split, open(file)) if w}
    k = [i for i, n in enumerate(names) if n in long]
    x, (y, s) = b[k], np.array([long[names[i]] for i in k]).T
    rng = np.random.default_rng(1)
    drawn = [np.corrcoef(x[i], y[i])[0, 1] for i in rng.integers(0, len(k), (4000, len(k)))]
    most = math.sqrt(max(0, 1 - (s**2).mean() / y.var(ddof=1)) * max(0, 1 - (e[k] ** 2).mean() / x.var(ddof=1)))
    print(f"\nBeside {len(k)} known worths: correlation {np.corrcoef(x, y)[0, 1]:+.2f} [{np.percentile(drawn, 2.5):+.2f}, "
          f"{np.percentile(drawn, 97.5):+.2f}], at best {most:.2f} with the noise of both; Elo there for one here {np.polyfit(x, y, 1)[0]:.2f}")
    for line in (-2, -3, -4, -5, -6):
        print(f"  below {line}: {(x < line).sum():2d} marked, {((x < line) & (y <= -3)).sum()} of the {(y <= -3).sum()} that lose 3 or more, "
              f"{((x < line) & (y > -1.5)).sum()} of the {(y > -1.5).sum()} above -1.5")


def check():
    """Made-up rules go in, the same come out."""
    import numpy as np

    rng = np.random.default_rng(1)
    true = np.array([-12, -6, -3, 0, 0, 0, 0, 3.0])
    x = rng.choice([-1.0, 1.0], (6000, len(true)))
    p = 0.5 + x @ true / 694.9
    y = rng.binomial(2, p[:, None], (6000, 2)).sum(1) - 2.0
    b, e = (v * PAIR_ELO for v in fit(x, y))
    assert (abs(b - true) < 4 * e).all(), (b, e)
    assert beliefs(-15, 2.2)[1] > 0.9 > 0.1 > beliefs(2, 2.2)[1]
    print("fine:", " ".join(f"{t:+.0f}:{v:+.1f}" for t, v in zip(true, b)), f"error {e.mean():.1f}")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(required=True)
    s = sub.add_parser("play")
    s.add_argument("--engine", required=True, help="built with --features tune")
    s.add_argument("--rules", required=True, help="names by commas, or a file with one a line")
    s.add_argument("--out", required=True, help="new file, one line for each pair")
    s.add_argument("--minutes", type=float, default=60)
    s.add_argument("--nodes", type=int, default=50000)
    s.add_argument("--cpus", help="as 20-31 (default: every CPU), one worker each")
    s.add_argument("--hash", type=int, default=32)
    s.add_argument("--nice", type=int, default=10)
    s.add_argument("--seed", type=int, default=1)
    s.set_defaults(do=play, table=True)
    s = sub.add_parser("send")
    s.add_argument("--ref", required=True, help="branch or commit with the rules, pushed or not")
    s.add_argument("--rules", required=True)
    s.add_argument("--nodes", type=int, default=50000)
    s.add_argument("--minutes", type=int, default=12)
    s.add_argument("--machines", type=int, default=20)
    s.add_argument("--hash", type=int, default=32)
    s.add_argument("--dry", action="store_true", help="make the commit, send nothing")
    s.set_defaults(do=send)
    s = sub.add_parser("read")
    s.add_argument("sources", nargs="+")
    s.add_argument("--rounds")
    s.set_defaults(do=lambda a: read(a.sources, a.rounds))
    s = sub.add_parser("check")
    s.set_defaults(do=lambda a: check())
    a = p.parse_args()
    a.do(a)


if __name__ == "__main__":
    main()
