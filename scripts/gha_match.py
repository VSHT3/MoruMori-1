#!/usr/bin/env python3
"""Sharded matches on GitHub Actions (.github/workflows/match.yml).

  scripts/gha_match.py dispatch --name NAME --new REF --base REF \
      --new-bench N --base-bench N [--new-net URL|FILE|-] [--base-net ...] \
      [--tc 60+0.6] [--hash 256] [--shards 20] [--pairs 50] [--seed S] [--equal-nodes] \
      [--threads 1] [--real-clock]
  scripts/gha_match.py combine RUN_ID [RUN_ID ...] [--elo0 0 --elo1 20]
  scripts/gha_match.py watch RUN_ID [--elo0 0 --elo1 20] [--dry-run]
  scripts/gha_match.py stats LL LD DD+WL WD WW [--elo0 0 --elo1 20]
  scripts/gha_match.py tally [--elo0 0 --elo1 20] LOG ...
  scripts/gha_match.py summarize ...     (run by the workflow in each shard)

dispatch starts the workflow (one job per shard, each playing `pairs` game
pairs on its own slice of books/MoruMori-v4.epd) and prints the run's id. A
net given as a local file is uploaded as an asset of the prerelease
`nets-test` of this repository (made if missing) and passed by its URL; `-`
plays the net bundled at that ref. --equal-nodes gives both sides the
baseline's node rate, so that a slower candidate is not charged for its
speed: for experiments, never to accept a change. --threads gives each side
that many search threads (games at a time = CPUs / threads). --real-clock
plays on the wall clock, without NodeTime and with nothing else running
beside the games: for several threads, because the node clock adds up the
nodes of all threads and cannot see how they shared the processor. combine downloads every shard's summary,
adds the pentanomials and prints Elo, normalised Elo and the SPRT LLR as
fastchess computes them (model=normalized, alpha = beta = 0.05). stats does
the same for counts given on the command line, in fastchess's Ptnml(0-2)
order: from the first engine's view, pairs scoring 0, 0.5, 1, 1.5, 2.

watch is the sequential test over a running match: the shards publish their
log at every tenth of their games, watch adds the finished pairs up, and as
soon as the LLR leaves (-2.94, 2.94) it cancels the run and combines what is
there. Runs of different threads or clocks are never added up. If the bounds are never reached the match plays to its end, which is
the cap. tally does the sums for any set of fastchess logs, finished or not
(the second lane stops itself with it). The Elo of a match that stopped early
leans towards the verdict: use it for the decision, never publish it.
"""
import argparse
import datetime
import glob
import hashlib
import json
import math
import os
import random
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


LLR_BOUND = math.log(0.95 / 0.05)  # alpha = beta = 0.05, both sides
MIN_PAIRS = 400  # no stop before this: an estimate from fewer pairs is no use to anyone later


def decided(ptnml, elo0, elo1):
    """1 (H1), -1 (H0) or 0 (play on) for a match looked at while it runs."""
    if sum(ptnml) < MIN_PAIRS:
        return 0
    llr = llr_pentanomial(ptnml, elo0, elo1)
    return 1 if llr >= LLR_BOUND else -1 if llr <= -LLR_BOUND else 0


def less_bias(ptnml, elo0, elo1, cap, looks=30, walks=4000):
    """Elo of a match the test stopped, with the pull of stopping taken out:
    the true value at which matches under the same bounds and cap would show
    the measured one on average (Whitehead 1986), by simulated walks."""
    elo, elo_err, nelo, nelo_err = elo_pentanomial(ptnml)
    sd, mid = NELO_SCALE / math.sqrt(2), (elo0 + elo1) / 2
    edge = LLR_BOUND * sd * sd / (elo1 - elo0)
    ns = sorted({max(MIN_PAIRS, round(cap * (i + 1) / looks)) for i in range(looks)})
    rng = random.Random(1)
    noise = [[rng.gauss(0, 1) for _ in ns] for _ in range(walks)]
    steps = [(n, sd * math.sqrt(n - m)) for m, n in zip([0] + ns, ns)]

    def shown(true):
        total = 0.0
        for walk in noise:
            s = 0.0
            for (n, scale), z in zip(steps, walk):
                s += z * scale
                if abs(s + n * (true - mid)) >= edge:
                    break
            total += s / n
        return true + total / walks

    lo, hi = nelo - 60, nelo + 60
    for _ in range(12):
        x = (lo + hi) / 2
        lo, hi = (x, hi) if shown(x) < nelo else (lo, x)
    return elo + (lo - nelo) * elo_err / nelo_err


def report(ptnml, elo0, elo1, cap=0):
    """Print the result; cap = the planned pairs of a match stopped early."""
    pairs = sum(ptnml)
    elo, elo_err, nelo, nelo_err = elo_pentanomial(ptnml)
    llr = llr_pentanomial(ptnml, elo0, elo1)
    lower, upper = -LLR_BOUND, LLR_BOUND
    verdict = "H1 (accept)" if llr >= upper else "H0 (reject)" if llr <= lower else "continue"
    print(f"Ptnml(0-2): {list(ptnml)}, {pairs} pairs, {2 * pairs} games")
    print(f"Elo: {elo:.2f} +/- {elo_err:.2f}, nElo: {nelo:.2f} +/- {nelo_err:.2f}")
    print(f"LLR: {llr:.2f} ({lower:.2f}, {upper:.2f}) [{elo0:g}, {elo1:g}] normalized: {verdict}")
    if cap:
        print(f"STOPPED EARLY after {pairs} of {cap} pairs. A test stops on a lucky (or unlucky) stretch, so the Elo "
              f"above leans towards the verdict; without that about {less_bias(ptnml, elo0, elo1, cap):+.1f}. "
              "For the decision only, not to be published.")


def tally(paths):
    """Games finished so far in fastchess logs, one log per shard, from new's
    view: (ptnml of the complete pairs, wins, losses, draws, time forfeits).
    fastchess -repeat plays opening k as games 2k-1 and 2k."""
    ptnml, wld, forfeits = [0] * 5, [0] * 3, 0
    for path in paths:
        half = {}
        for no, white, result, why in re.findall(
                r"^Finished game (\d+) \((\w+) vs \w+\): (1-0|0-1|1/2-1/2) \{(.*)\}",
                open(path, encoding="utf-8", errors="replace").read(), re.M):
            points = 1 if "/" in result else 2 * ((result == "1-0") == (white == "new"))
            wld[(1, 2, 0)[points]] += 1
            forfeits += "loses on time" in why
            k = (int(no) - 1) // 2
            if k in half:
                ptnml[half.pop(k) + points] += 1
            else:
                half[k] = points
    return ptnml, *wld, forfeits


def tally_cmd(a):
    ptnml, w, l, d, forfeits = tally(a.logs)
    if a.short:  # for lane2.sh: decision, wins, losses, draws, forfeits, ptnml
        print(decided(ptnml, a.elo0, a.elo1), w, l, d, forfeits, *ptnml)
        return
    print(f"Games: {w + l + d}, Wins: {w}, Losses: {l}, Draws: {d}, time forfeits {forfeits}")
    report(ptnml, a.elo0, a.elo1, a.cap)


# Workflow side: one shard's summary.

def summarize(a):
    log = open(a.log, encoding="utf-8", errors="replace").read()
    games = re.findall(r"Games: (\d+), Wins: (\d+), Losses: (\d+), Draws: (\d+)", log)
    ptnml = re.findall(r"Ptnml\(0-2\): \[(\d+), (\d+), (\d+), (\d+), (\d+)\]", log)
    if not games or not ptnml:
        sys.exit(f"{a.log}: no final result from fastchess")
    if a.clock == "real":  # played in tenths, each with a result of its own
        n, w, l, d = (sum(map(int, column)) for column in zip(*games))
        ptnml = [[sum(map(int, column)) for column in zip(*ptnml)]]
        if (ptnml[0], w, l, d) != tally([a.log])[:4]:
            sys.exit(f"{a.log}: the results of the tenths do not add up to the games in the log")
    else:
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
        "threads": a.threads, "clock": a.clock,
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


def plan_of(title):
    """Shards, pairs per shard, threads and clock of a run, from the end of
    its title: `10+0.1 4T real 20x100`. One thread and the node clock, the
    defaults, are not named."""
    m = re.search(r"(?: (\d+)T)?( real)? (\d+)x(\d+)$", title)
    return int(m[3]), int(m[4]), int(m[1] or 1), "real" if m[2] else "node"


def kind(threads, clock):
    return f"{threads} thread{'s' if threads > 1 else ''}, {clock} clock"


def dispatch(a):
    if a.real_clock and a.equal_nodes:
        sys.exit("--equal-nodes needs the node clock")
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
    # Named only when asked for, so that --ref may point at an older workflow.
    if a.threads != 1:
        fields["threads"] = a.threads
    if a.real_clock:
        fields["clock"] = "real"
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


def watch(a):
    """Poll the shards' published logs; cancel and combine once decided."""
    run, cap, seen = str(a.run_id), 0, {}
    with tempfile.TemporaryDirectory() as tmp:
        while True:
            try:
                state = json.loads(gh("run", "view", run, "--json", "status,displayTitle"))
                names = gh("api", "--paginate", f"repos/{{owner}}/{{repo}}/actions/runs/{run}/artifacts?per_page=100",
                           "-q", ".artifacts[].name").split()
                new = {}
                for name in names:
                    m = re.fullmatch(r"look-(\d+)-shard-(\d+)", name)
                    if m and int(m[1]) > max(seen.get(m[2], 0), new.get(m[2], 0)):
                        new[m[2]] = int(m[1])
                for shard, look in new.items():
                    dest = os.path.join(tmp, shard, str(look))
                    gh("run", "download", run, "--name", f"look-{look}-shard-{shard}", "--dir", dest)
                    seen[shard] = look
            except subprocess.CalledProcessError as e:  # the network, or GitHub: the match goes on, so do we
                print(f"gh: {(e.stderr or '').strip()[:200]}", file=sys.stderr)
                time.sleep(a.every)
                continue
            if state["status"] == "completed":
                print(f"{run}: played to its end, no early stop")
                break
            if new:
                planned, pairs, _, _ = plan_of(state["displayTitle"])
                cap = planned * pairs
                ptnml, _, _, _, forfeits = tally([os.path.join(tmp, s, str(k), "fastchess.log") for s, k in seen.items()])
                verdict, n = decided(ptnml, a.elo0, a.elo1), sum(ptnml)
                llr = llr_pentanomial(ptnml, a.elo0, a.elo1) if n else 0.0
                print(f"{datetime.datetime.now():%H:%M} {n} of {cap} pairs {ptnml} LLR {llr:.2f}"
                      + (f", {forfeits} time losses" if forfeits else ""), flush=True)
                if verdict:
                    print(f"decided: {'H1 (accept)' if verdict > 0 else 'H0 (reject)'}", flush=True)
                    if a.dry_run:
                        return
                    gh("run", "cancel", run)
                    while json.loads(gh("run", "view", run, "--json", "status"))["status"] != "completed":
                        time.sleep(10)
                    break
            time.sleep(a.every)
    a.run_ids = [run]
    combine(a)


def combine(a):
    shards, cap, cancelled, kinds = [], 0, False, {}
    for run in a.run_ids:
        info = json.loads(gh("run", "view", str(run), "--json", "displayTitle,conclusion"))
        planned, pairs, threads, clock = plan_of(info["displayTitle"])
        kinds.setdefault(kind(threads, clock), f"run {run}")
        cap += planned * pairs
        cancelled |= info["conclusion"] == "cancelled"
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run(["gh", "run", "download", str(run), "--pattern", "shard-*", "--dir", tmp], check=True)
            for log in sorted(glob.glob(os.path.join(tmp, "shard-*", "fastchess.log"))):
                summary = os.path.join(os.path.dirname(log), "summary.json")
                if os.path.exists(summary):
                    shards.append(json.load(open(summary)))
                    # Shards from before there was a choice do not say.
                    how = kind(shards[-1].get("threads", 1), shards[-1].get("clock", "node"))
                    kinds.setdefault(how, f"run {run} {os.path.basename(os.path.dirname(log))}")
                    continue
                ptnml, w, l, d, forfeits = tally([log])  # cancelled while it played
                if w + l + d:
                    shards.append({"ptnml": ptnml, "wins": w, "losses": l, "draws": d, "games": w + l + d,
                                   "forfeits": forfeits})
    if len(kinds) > 1:
        sys.exit("not added up, these are different matches: "
                 + "; ".join(f"{how} ({where})" for how, where in kinds.items()))
    if not shards:
        sys.exit("no games found")
    whole = [s for s in shards if "new" in s]
    if whole:
        first = whole[0]
        print(f"{first['name']}: new {first['new']['ref']} ({first['new']['sha'][:10]}, net {first['new']['net']}) vs "
              f"base {first['base']['ref']} ({first['base']['sha'][:10]}, net {first['base']['net']}), "
              f"{clock} clock {first['tc']}, Hash {first['hash']}" + (f", {threads} threads" if threads > 1 else ""))
    else:
        print(info["displayTitle"])
    ptnml = [sum(s["ptnml"][i] for s in shards) for i in range(5)]
    w, l, d, n = (sum(s[k] for s in shards) for k in ("wins", "losses", "draws", "games"))
    print(f"shards: {len(whole)} finished, {len(shards) - len(whole)} cut off; {sum(ptnml)} of {cap} pairs")
    print(f"Games: {n}, Wins: {w}, Losses: {l}, Draws: {d}")
    if whole:
        tl = {k: sum(s["time_losses"][k] for s in whole) for k in ("new", "base")}
        rates = {k: sorted({s[k]["node_time"] for s in whole}) for k in ("new", "base")}
        cpus = sorted({s["cpu"] for s in whole})
        print(f"Finished shards: time losses new {tl['new']} base {tl['base']}; "
              + (f"NodeTime new {rates['new']} base {rates['base']}; " if clock == "node" else "")
              + f"CPUs: {'; '.join(cpus)}")
    forfeits = sum(s.get("forfeits", 0) for s in shards)
    if forfeits:
        print(f"Shards cut off: {forfeits} time losses")
    report(ptnml, a.elo0, a.elo1, cap if cancelled else 0)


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
    d.add_argument("--threads", default=1, type=int, help="search threads of each side")
    d.add_argument("--real-clock", action="store_true", help="the wall clock instead of the node clock")
    d.set_defaults(func=dispatch)

    c = sub.add_parser("combine", help="combine the shards of one or more runs")
    c.add_argument("run_ids", nargs="+")
    c.add_argument("--elo0", type=float, default=0.0)
    c.add_argument("--elo1", type=float, default=20.0)
    c.set_defaults(func=combine)

    v = sub.add_parser("watch", help="stop a running match as soon as the test has decided")
    v.add_argument("run_id")
    v.add_argument("--elo0", type=float, default=0.0)
    v.add_argument("--elo1", type=float, default=20.0)
    v.add_argument("--every", type=int, default=60, help="seconds between looks")
    v.add_argument("--dry-run", action="store_true", help="say when it would stop, cancel nothing")
    v.set_defaults(func=watch)

    y = sub.add_parser("tally", help="result so far of fastchess logs, one per shard")
    y.add_argument("logs", nargs="+")
    y.add_argument("--elo0", type=float, default=0.0)
    y.add_argument("--elo1", type=float, default=20.0)
    y.add_argument("--cap", type=int, default=0, help="planned pairs, if the match was stopped early")
    y.add_argument("--short", action="store_true", help="one line of numbers, for lane2.sh")
    y.set_defaults(func=tally_cmd)

    s = sub.add_parser("stats", help="Elo and LLR of a pentanomial")
    s.add_argument("ptnml", nargs=5, type=int, metavar="N")
    s.add_argument("--elo0", type=float, default=0.0)
    s.add_argument("--elo1", type=float, default=20.0)
    s.add_argument("--cap", type=int, default=0, help="planned pairs, if the match was stopped early")
    s.set_defaults(func=lambda a: report(a.ptnml, a.elo0, a.elo1, a.cap))

    m = sub.add_parser("median-nps", help="median nps of bench outputs on stdin")
    m.set_defaults(func=lambda a: print(median_nps(sys.stdin.read())))

    z = sub.add_parser("summarize", help="(workflow) one shard's summary.json")
    for k in ("log", "pgn", "out", "name", "run-id", "tc", "seed", "cpu", "seconds",
              "new-ref", "new-sha", "new-net", "base-ref", "base-sha", "base-net"):
        z.add_argument(f"--{k}", required=True)
    for k in ("shard", "shards", "pairs", "start", "hash", "nproc", "concurrency",
              "new-bench", "new-nps", "new-rate", "base-bench", "base-nps", "base-rate"):
        z.add_argument(f"--{k}", required=True, type=int)
    z.add_argument("--threads", type=int, default=1)
    z.add_argument("--clock", choices=("node", "real"), default="node")
    z.set_defaults(func=summarize)

    a = p.parse_args()
    if a.cmd in ("dispatch", "combine", "watch"):
        # gh finds the repository from the checkout this script is in.
        os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
    a.func(a)


if __name__ == "__main__":
    main()
