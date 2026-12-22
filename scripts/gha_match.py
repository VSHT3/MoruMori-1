#!/usr/bin/env python3
"""Sharded node-clock matches on GitHub Actions (.github/workflows/match.yml).

  scripts/gha_match.py dispatch --name NAME --new REF --base REF \
      --new-bench N --base-bench N [--new-net URL|FILE|-] [--base-net ...] \
      [--tc 60+0.6] [--hash 256] [--shards 20] [--pairs 50] [--seed S] [--equal-nodes]
  scripts/gha_match.py combine RUN_ID [RUN_ID ...] [--elo0 0 --elo1 20]
  scripts/gha_match.py stats LL LD DD+WL WD WW [--elo0 0 --elo1 20]
  scripts/gha_match.py summarize ...     (run by the workflow in each shard)

dispatch starts the workflow (one job per shard, each playing `pairs` game
pairs on its own slice of books/MoruMori-v4.epd) and prints the run's id. A
net given as a local file is uploaded as an asset of the prerelease
`nets-test` of this repository (made if missing) and passed by its URL; `-`
plays the net bundled at that ref. --equal-nodes gives both sides the
baseline's node rate, so that a slower candidate is not charged for its
speed: for experiments, never to accept a change. combine downloads every shard's summary,
adds the pentanomials and prints Elo, normalised Elo and the SPRT LLR as
fastchess computes them (model=normalized, alpha = beta = 0.05). stats does
the same for counts given on the command line, in fastchess's Ptnml(0-2)
order: from the first engine's view, pairs scoring 0, 0.5, 1, 1.5, 2.
"""
import argparse
import datetime
import glob
import hashlib
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time

WORKFLOW = "match.yml"
NET_RELEASE = "nets-test"


# Statistics, ported from fastchess v1.8.3 (src/matchmaking/sprt/sprt.cpp and
# src/matchmaking/elo/elo_pentanomial.cpp) so the numbers are the same.

CI95 = 1.959963984540054
NELO_SCALE = 800.0 / math.log(10)


def score_to_elo(score):
    if not 0 < score < 1:
        return math.copysign(math.inf, score - 0.5)
    return -400.0 * math.log10(1.0 / score - 1.0)


def elo_pentanomial(ptnml):
    """(Elo, +/-, nElo, +/-) of a pentanomial [LL, LD, DD+WL, WD, WW]."""
    pairs = sum(ptnml)
    p = [n / pairs for n in ptnml]
    xs = (0.0, 0.25, 0.5, 0.75, 1.0)
    score = sum(x * q for x, q in zip(xs, p))
    var = sum(q * (x - score) ** 2 for x, q in zip(xs, p))
    half = CI95 * math.sqrt(var / pairs)
    hi, lo = score + half, score - half

    def nelo(s):
        # fastchess prints nan when every pair scored the same.
        return (s - 0.5) / math.sqrt(2 * var) * NELO_SCALE if var else math.nan

    return (score_to_elo(score), (score_to_elo(hi) - score_to_elo(lo)) / 2.0,
            nelo(score), (nelo(hi) - nelo(lo)) / 2.0)


def _itp(f, a, b, f_a, f_b, k_1, k_2, n_0, epsilon):
    # Oliveira and Takahashi's ITP root finder, as in fastchess.
    if f_a > 0:
        a, b, f_a, f_b = b, a, f_b, f_a
    n_half = math.ceil(math.log2(abs(b - a) / (2.0 * epsilon)))
    n_max = n_half + n_0
    i = 0
    while abs(b - a) > 2.0 * epsilon:
        x_half = (a + b) / 2.0
        r = epsilon * 2.0 ** (n_max - i) - (b - a) / 2.0
        delta = k_1 * (b - a) ** k_2
        x_f = (f_b * a - f_a * b) / (f_b - f_a)
        sigma = (x_half - x_f) / abs(x_half - x_f)
        x_t = x_f + sigma * delta if delta <= abs(x_half - x_f) else x_half
        x_itp = x_t if abs(x_t - x_half) <= r else x_half - sigma * r
        f_itp = f(x_itp)
        if f_itp == 0.0:
            a = b = x_itp
        elif math.copysign(1.0, f_itp) < 0:
            a, f_a = x_itp, f_itp
        else:
            b, f_b = x_itp, f_itp
        i += 1
    return (a + b) / 2.0


def _llr_normalized(total, scores, probs, t0, t1):
    n = len(scores)

    def mle(mu_ref, t_star):
        p = [1.0 / n] * n
        for _ in range(10):
            mu = sum(s * q for s, q in zip(scores, p))
            var = sum(q * (s - mu) ** 2 for s, q in zip(scores, p))
            sigma = math.sqrt(var)
            phi = [a - mu_ref - 0.5 * t_star * sigma * (1.0 + ((a - mu) / sigma) ** 2) for a in scores]
            theta = _itp(lambda x: sum(ph * f / (1.0 + x * f) for ph, f in zip(probs, phi)),
                         -1.0 / max(phi), -1.0 / min(phi), math.inf, -math.inf, 0.1, 2.0, 0.99, 1e-7)
            new = [ph / (1.0 + theta * f) for ph, f in zip(probs, phi)]
            diff = max(abs(x - y) for x, y in zip(new, p))
            p = new
            if diff < 1e-4:
                break
        return p

    p0, p1 = mle(0.5, t0), mle(0.5, t1)
    return total * sum(q * (math.log(b) - math.log(a)) for q, a, b in zip(probs, p0, p1))


def llr_pentanomial(ptnml, elo0, elo1):
    """fastchess's LLR for -sprt model=normalized with pentanomial reports."""
    reg = [n if n else 1e-3 for n in ptnml]
    total = sum(reg)
    probs = [n / total for n in reg]
    t0 = math.sqrt(2.0) * elo0 / NELO_SCALE
    t1 = math.sqrt(2.0) * elo1 / NELO_SCALE
    return _llr_normalized(total, (0.0, 0.25, 0.5, 0.75, 1.0), probs, t0, t1)


def report(ptnml, elo0, elo1, alpha=0.05, beta=0.05):
    pairs = sum(ptnml)
    elo, elo_err, nelo, nelo_err = elo_pentanomial(ptnml)
    llr = llr_pentanomial(ptnml, elo0, elo1)
    lower, upper = math.log(beta / (1 - alpha)), math.log((1 - beta) / alpha)
    verdict = "H1 (accept)" if llr >= upper else "H0 (reject)" if llr <= lower else "continue"
    print(f"Ptnml(0-2): {list(ptnml)}, {pairs} pairs, {2 * pairs} games")
    print(f"Elo: {elo:.2f} +/- {elo_err:.2f}, nElo: {nelo:.2f} +/- {nelo_err:.2f}")
    print(f"LLR: {llr:.2f} ({lower:.2f}, {upper:.2f}) [{elo0:g}, {elo1:g}] normalized: {verdict}")


# Workflow side: one shard's summary.

def summarize(a):
    log = open(a.log, encoding="utf-8", errors="replace").read()
    games = re.findall(r"Games: (\d+), Wins: (\d+), Losses: (\d+), Draws: (\d+)", log)
    ptnml = re.findall(r"Ptnml\(0-2\): \[(\d+), (\d+), (\d+), (\d+), (\d+)\]", log)
    if not games or not ptnml:
        sys.exit(f"{a.log}: no final result from fastchess")
    n, w, l, d = map(int, games[-1])
    # Time losses from the PGN: the side that scored 0 in a time forfeit.
    time_losses = {"new": 0, "base": 0}
    if os.path.exists(a.pgn):
        for game in re.split(r"\n(?=\[Event )", open(a.pgn, encoding="utf-8", errors="replace").read()):
            if 'Termination "time forfeit"' not in game:
                continue
            tag = dict(re.findall(r'^\[(\w+) "([^"]*)"\]', game, re.M))
            loser = tag.get("White") if tag.get("Result") == "0-1" else tag.get("Black")
            if loser in time_losses:
                time_losses[loser] += 1
    out = {
        "name": a.name, "run_id": a.run_id, "shard": a.shard, "shards": a.shards,
        "pairs_requested": a.pairs, "opening_start": a.start, "seed": a.seed, "tc": a.tc, "hash": a.hash,
        "new": {"ref": a.new_ref, "sha": a.new_sha, "net": a.new_net, "bench": a.new_bench,
                "nps": a.new_nps, "node_time": a.new_rate},
        "base": {"ref": a.base_ref, "sha": a.base_sha, "net": a.base_net, "bench": a.base_bench,
                 "nps": a.base_nps, "node_time": a.base_rate},
        "games": n, "wins": w, "losses": l, "draws": d,
        "ptnml": [int(x) for x in ptnml[-1]], "time_losses": time_losses,
        "cpu": a.cpu, "nproc": a.nproc, "concurrency": a.concurrency, "seconds": json.loads(a.seconds),
    }
    with open(a.out, "w") as f:
        json.dump(out, f, indent=1)
    print(json.dumps(out, indent=1))


def median_nps(text):
    """Median nps of `bench` outputs (one per line: '<nodes> nodes <nps> nps')."""
    v = sorted(int(m) for m in re.findall(r"(\d+) nps", text))
    return v[len(v) // 2]


# Local side.

def gh(*args, capture=True):
    r = subprocess.run(["gh", *args], check=True, text=True, capture_output=capture)
    return r.stdout.strip() if capture else ""


def pin(ref):
    """The commit a ref names now. Shards start over hours as runners free up;
    a branch name would let a later shard build a later commit."""
    sha = gh("api", f"repos/{{owner}}/{{repo}}/commits/{ref}", "-q", ".sha")
    if sha != ref:
        print(f"{ref} -> {sha}", file=sys.stderr)
    return sha


def publish_net(path):
    """Upload a local net to the nets-test prerelease; return its URL."""
    repo = gh("repo", "view", "--json", "nameWithOwner", "-q", ".nameWithOwner")
    digest = hashlib.sha256(open(path, "rb").read()).hexdigest()[:12]
    base = os.path.basename(path)
    stem, ext = os.path.splitext(base)
    name = f"{stem}-{digest}{ext or '.nnue'}"
    view = subprocess.run(["gh", "release", "view", NET_RELEASE, "--json", "assets", "-q", ".assets[].name"],
                          capture_output=True, text=True)
    if view.returncode != 0:
        gh("release", "create", NET_RELEASE, "--prerelease", "--title", NET_RELEASE,
           "--notes", "Candidate networks for matches on GitHub Actions (scripts/gha_match.py). Not releases.")
    # The name carries the file's digest, so an asset of that name is this file.
    if name not in view.stdout.split():
        with tempfile.TemporaryDirectory() as tmp:
            staged = os.path.join(tmp, name)
            shutil.copyfile(path, staged)
            gh("release", "upload", NET_RELEASE, staged, "--clobber")
    url = f"https://github.com/{repo}/releases/download/{NET_RELEASE}/{name}"
    print(f"{path} -> {url}", file=sys.stderr)
    return url


def dispatch(a):
    nets = {}
    for side in ("new", "base"):
        net = getattr(a, f"{side}_net")
        if net != "-" and not net.startswith("https://"):
            if not os.path.isfile(net):
                sys.exit(f"--{side}-net: {net} is neither -, an https URL nor a file")
            net = publish_net(net)
        nets[side] = net
    if a.shards * a.pairs > 8192:
        print(f"warning: {a.shards * a.pairs} pairs > 8192 book lines; openings will repeat", file=sys.stderr)
    fields = {
        "name": a.name, "new_ref": pin(a.new), "base_ref": pin(a.base), "new_net": nets["new"], "base_net": nets["base"],
        "new_bench": a.new_bench, "base_bench": a.base_bench, "tc": a.tc, "hash": a.hash,
        "shards": a.shards, "pairs": a.pairs, "seed": a.seed, "equal_nodes": str(a.equal_nodes).lower(),
    }
    started = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(seconds=5)
    cmd = ["workflow", "run", WORKFLOW]
    if a.ref:
        cmd += ["--ref", a.ref]
    for k, v in fields.items():
        cmd += ["-f", f"{k}={v}"]
    gh(*cmd)
    # The dispatch API returns no id; find the run by its title.
    for _ in range(30):
        time.sleep(3)
        runs = json.loads(gh("run", "list", "--workflow", WORKFLOW, "--event", "workflow_dispatch", "--limit", "20",
                             "--json", "databaseId,displayTitle,createdAt,url"))
        for r in runs:
            created = datetime.datetime.fromisoformat(r["createdAt"].replace("Z", "+00:00"))
            if created >= started and r["displayTitle"].startswith(f"match {a.name}:"):
                print(r["url"], file=sys.stderr)
                print(r["databaseId"])
                return
    sys.exit("dispatched, but the run did not show up; see `gh run list --workflow match.yml`")


def combine(a):
    shards = []
    for run in a.run_ids:
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run(["gh", "run", "download", str(run), "--pattern", "shard-*", "--dir", tmp], check=True)
            for path in sorted(glob.glob(os.path.join(tmp, "shard-*", "summary.json"))):
                shards.append(json.load(open(path)))
    if not shards:
        sys.exit("no shard summaries found")
    first = shards[0]
    expected = sum({s["run_id"]: s["shards"] for s in shards}.values())
    print(f"{first['name']}: new {first['new']['ref']} ({first['new']['sha'][:10]}, net {first['new']['net']}) vs "
          f"base {first['base']['ref']} ({first['base']['sha'][:10]}, net {first['base']['net']}), "
          f"node clock {first['tc']}, Hash {first['hash']}")
    print(f"shards: {len(shards)} of {expected}" + ("" if len(shards) == expected else "  (some failed or missing)"))
    ptnml = [sum(s["ptnml"][i] for s in shards) for i in range(5)]
    w, l, d, n = (sum(s[k] for s in shards) for k in ("wins", "losses", "draws", "games"))
    tl = {k: sum(s["time_losses"][k] for s in shards) for k in ("new", "base")}
    rates = {k: sorted({s[k]["node_time"] for s in shards}) for k in ("new", "base")}
    cpus = sorted({s["cpu"] for s in shards})
    print(f"Games: {n}, Wins: {w}, Losses: {l}, Draws: {d}, time losses new {tl['new']} base {tl['base']}")
    print(f"NodeTime new {rates['new']} base {rates['base']}; CPUs: {'; '.join(cpus)}")
    report(ptnml, a.elo0, a.elo1)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)

    d = sub.add_parser("dispatch", help="start a match on Actions")
    d.add_argument("--name", required=True)
    d.add_argument("--new", required=True, help="git ref of the candidate")
    d.add_argument("--base", required=True, help="git ref of the baseline")
    d.add_argument("--new-net", default="-", help="https URL, local .nnue file, or - for the bundled net")
    d.add_argument("--base-net", default="-")
    d.add_argument("--new-bench", required=True, type=int)
    d.add_argument("--base-bench", required=True, type=int)
    d.add_argument("--tc", default="60+0.6")
    d.add_argument("--hash", default=256, type=int)
    d.add_argument("--shards", default=20, type=int)
    d.add_argument("--pairs", default=50, type=int)
    d.add_argument("--seed", default="", help="opening shuffle seed (default: the run id)")
    d.add_argument("--ref", default="", help="branch holding the workflow to run (default: the default branch)")
    d.add_argument("--equal-nodes", action="store_true", help="both sides at the baseline's node rate")
    d.set_defaults(func=dispatch)

    c = sub.add_parser("combine", help="combine the shards of one or more runs")
    c.add_argument("run_ids", nargs="+")
    c.add_argument("--elo0", type=float, default=0.0)
    c.add_argument("--elo1", type=float, default=20.0)
    c.set_defaults(func=combine)

    s = sub.add_parser("stats", help="Elo and LLR of a pentanomial")
    s.add_argument("ptnml", nargs=5, type=int, metavar="N")
    s.add_argument("--elo0", type=float, default=0.0)
    s.add_argument("--elo1", type=float, default=20.0)
    s.set_defaults(func=lambda a: report(a.ptnml, a.elo0, a.elo1))

    m = sub.add_parser("median-nps", help="median nps of bench outputs on stdin")
    m.set_defaults(func=lambda a: print(median_nps(sys.stdin.read())))

    z = sub.add_parser("summarize", help="(workflow) one shard's summary.json")
    for k in ("log", "pgn", "out", "name", "run-id", "tc", "seed", "cpu", "seconds",
              "new-ref", "new-sha", "new-net", "base-ref", "base-sha", "base-net"):
        z.add_argument(f"--{k}", required=True)
    for k in ("shard", "shards", "pairs", "start", "hash", "nproc", "concurrency",
              "new-bench", "new-nps", "new-rate", "base-bench", "base-nps", "base-rate"):
        z.add_argument(f"--{k}", required=True, type=int)
    z.set_defaults(func=summarize)

    a = p.parse_args()
    if a.cmd in ("dispatch", "combine"):
        # gh finds the repository from the checkout this script is in.
        os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
    a.func(a)


if __name__ == "__main__":
    main()
