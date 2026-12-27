#!/usr/bin/env python3
"""Sharded matches on GitHub Actions (.github/workflows/match.yml).

  scripts/gha_match.py dispatch --name NAME --new REF --base REF \
      --new-bench N --base-bench N [--new-net URL|FILE|-] [--base-net ...] \
      [--tc 60+0.6] [--hash 256] [--shards 20] [--pairs 50] [--seed S] [--equal-nodes] \
      [--threads 1] [--real-clock] [--rate games|bench] [--variant fischerandom] [--book MoruMori-v5]
  scripts/gha_match.py combine RUN_ID [RUN_ID ...] --elo0 0 --elo1 10
  scripts/gha_match.py watch RUN_ID --elo0 0 --elo1 10 [--dry-run]
  scripts/gha_match.py stats LL LD DD+WL WD WW [--elo0 0 --elo1 20]
  scripts/gha_match.py tally [--elo0 0 --elo1 20] LOG ...
  scripts/gha_match.py speed-ratio NEW BASE ...   (run by each shard and each host of lane 2)
  scripts/gha_match.py played PGN ...
  scripts/gha_match.py setup ...         (run by the workflow in each shard, before its first game)
  scripts/gha_match.py summarize ...     (run by the workflow in each shard)

dispatch starts the workflow (one job per shard, each playing `pairs` game
pairs on its own slice of books/MoruMori-v4.epd) and prints the run's id. A
net given as a local file is uploaded as an asset of the prerelease
`nets-test` of this repository (made if missing) and passed by its URL; `-`
plays the net bundled at that ref. --equal-nodes gives both sides the
baseline's node rate, so that a slower candidate is not charged for its
speed: for experiments, never to accept a change. --threads gives each side
that many search threads (games at a time = CPUs / threads, under the real
clock physical cores / threads). --real-clock
plays on the wall clock, without NodeTime and with nothing else running
beside the games: for changes of the time management, and for several threads, because the node clock adds up the
nodes of all threads and cannot see how they shared the processor. --rate
says how the new side's node rate is measured: `games` (the default) by
speed-ratio, `bench` by its own bench, as before 2026-12-24. --variant
fischerandom plays Chess960, on books/MoruMori-frc-v1.epd. --book names another file of books/ (without
.epd) at the ref the workflow runs from (--ref), and more pairs than that has lines are refused (on the default
book of the variant there is a warning); two matches with one --seed on two books of one length play the same
line numbers of each. combine downloads every shard's summary,
adds the pentanomials and prints Elo, normalised Elo and the SPRT LLR as
fastchess computes them (model=normalized, alpha = beta = 0.05). stats does
the same for counts given on the command line, in fastchess's Ptnml(0-2)
order: from the first engine's view, pairs scoring 0, 0.5, 1, 1.5, 2.

watch is the sequential test over a running match: the shards publish their
log at every tenth of their games, watch adds the finished pairs up, and as
soon as the LLR leaves (-2.94, 2.94) it cancels the run and combines what is
there. If the bounds are never reached the match plays to its end, which is
the cap. watch and combine have no default bounds: 0 10 for a search change,
0 20 for a network, -10 0 for a simplification. combine never adds up runs
whose variant, book, builds, networks (the files, not only their addresses),
benches, clock, threads, hash or way of measuring the rate differ, nor one run
twice, nor runs that played the same openings (one --seed). If shards of a run
that nobody stopped are missing, or games were lost by a crash, its first line
says so; watch stops no match on such games. tally does the sums for any set of
fastchess logs, finished or not (the second lane stops itself with it). The Elo
of a match that stopped early leans towards the verdict: use it for the
decision, never publish it.

speed-ratio measures how fast NEW is as a share of BASE when they play: in
seats of whole games, on the node clock, every board busy. bench cannot say
it: another net walks another mix of nodes there. played says how fast
the two were in the games themselves, from PGNs with nodes, beside what they
were charged: the check on speed-ratio, printed for every match.
"""
import argparse
import datetime
import glob
import hashlib
import itertools
import json
import math
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

WORKFLOW = "match.yml"
BOOKS = {"standard": "MoruMori-v4", "fischerandom": "MoruMori-frc-v1"}  # the default of each variant
BOOK = BOOKS["standard"]
NET_RELEASE = "nets-test"
CLOCK_MS = 6000  # a side's clock in speed_ratio: three seats a board take under two minutes
GAMES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "speed_games.txt")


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
        apart = x_half - x_f
        sigma = apart / abs(apart) if apart else 0.0  # both the same point: no side to lean to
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
    if not pairs:
        sys.exit("no pair of games is complete yet")
    elo, elo_err, nelo, nelo_err = elo_pentanomial(ptnml)
    llr = llr_pentanomial(ptnml, elo0, elo1)
    lower, upper = -LLR_BOUND, LLR_BOUND
    verdict = "H1 (accept)" if llr >= upper else "H0 (reject)" if llr <= lower else "continue"
    if verdict != "continue" and pairs < MIN_PAIRS:
        verdict += f", but it counts from {MIN_PAIRS} pairs on"
    print(f"Ptnml(0-2): {list(ptnml)}, {pairs} pairs, {2 * pairs} games")
    print(f"Elo: {elo:.2f} +/- {elo_err:.2f}, nElo: {nelo:.2f} +/- {nelo_err:.2f}")
    print(f"LLR: {llr:.2f} ({lower:.2f}, {upper:.2f}) [{elo0:g}, {elo1:g}] normalized: {verdict}")
    if cap:
        print(f"STOPPED EARLY after {pairs} of {cap} pairs. A test stops on a lucky (or unlucky) stretch, so the Elo "
              f"above leans towards the verdict; without that about {less_bias(ptnml, elo0, elo1, cap):+.1f}. "
              "The +/- is one for a fixed length: where a test may stop a match it holds the true value 90 to 94 times "
              "in 100, not 95. For the decision only, not to be published.")


BROKEN = r"disconnects|connection stalls|illegal move"  # with -recover fastchess counts these as lost games


def tally(paths, without=None):
    """Games finished so far in fastchess logs, one log per shard, from new's
    view: (ptnml of the complete pairs, wins, losses, draws, time forfeits).
    fastchess -repeat plays opening k as games 2k-1 and 2k. Pairs with a game
    that ended as `without` says are left out of the ptnml."""
    ptnml, wld, forfeits = [0] * 5, [0] * 3, 0
    for path in paths:
        half = {}
        for no, white, result, why in re.findall(
                r"^Finished game (\d+) \((\w+) vs \w+\): (1-0|0-1|1/2-1/2) \{(.*)\}",
                open(path, encoding="utf-8", errors="replace").read(), re.M):
            points = 1 if "/" in result else 2 * ((result == "1-0") == (white == "new"))
            wld[(1, 2, 0)[points]] += 1
            forfeits += "loses on time" in why
            if without and re.search(without, why):
                points = math.nan
            k = (int(no) - 1) // 2
            if k in half:
                both = half.pop(k) + points
                if both == both:
                    ptnml[both] += 1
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


# Workflow side: one shard's setup and summary.

def setup(a):
    """What a shard plays, written before its first game: a shard that is
    cancelled still says it."""
    out = {
        "name": a.name, "run_id": a.run_id, "shard": a.shard, "shards": a.shards,
        "pairs_requested": a.pairs, "opening_start": a.start, "seed": a.seed, "tc": a.tc, "hash": a.hash,
        "threads": a.threads, "clock": a.clock, "rate": a.rate, "variant": a.variant,
        "book": a.book, "book_sha256": a.book_sha256,
        "new": {"ref": a.new_ref, "sha": a.new_sha, "net": a.new_net, "net_sha256": a.new_net_sha256, "bench": a.new_bench,
                "nps": a.new_nps, "node_time": a.new_rate},
        "base": {"ref": a.base_ref, "sha": a.base_sha, "net": a.base_net, "net_sha256": a.base_net_sha256, "bench": a.base_bench,
                 "nps": a.base_nps, "node_time": a.base_rate},
        "cpu": a.cpu, "nproc": a.nproc, "concurrency": a.concurrency,
    }
    with open(a.out, "w") as f:
        json.dump(out, f, indent=1)


def summarize(a):
    log = open(a.log, encoding="utf-8", errors="replace").read()
    games = re.findall(r"Games: (\d+), Wins: (\d+), Losses: (\d+), Draws: (\d+)", log)
    ptnml = re.findall(r"Ptnml\(0-2\): \[(\d+), (\d+), (\d+), (\d+), (\d+)\]", log)
    if not games or not ptnml:
        sys.exit(f"{a.log}: no final result from fastchess")
    out = json.load(open(a.setup))
    if out["clock"] == "real":  # played in tenths, each with a result of its own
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
    out |= {
        "games": n, "wins": w, "losses": l, "draws": d,
        "ptnml": [int(x) for x in ptnml[-1]], "time_losses": time_losses,
        "speed_played": played([a.pgn]) if os.path.exists(a.pgn) else None, "seconds": json.loads(a.seconds),
    }
    with open(a.out, "w") as f:
        json.dump(out, f, indent=1)
    print(json.dumps(out, indent=1))


def median_nps(text):
    """Median nps of `bench` outputs (one per line: '<nodes> nodes <nps> nps')."""
    v = sorted(int(m) for m in re.findall(r"(\d+) nps", text))
    return v[len(v) // 2]


class Player:
    """An engine under UCI on the node clock, for speed_ratio."""

    def __init__(self, path, rate, a):
        self.p = subprocess.Popen([path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        for name, value in (("Hash", a.hash), ("Threads", a.threads), ("NodeTime", rate)):
            self.say(f"setoption name {name} value {value}")

    def say(self, line):
        self.p.stdin.write(line + "\n")

    def until(self, word):
        """Read up to the line that starts with word; nodes and ms of the last info."""
        nodes = ms = 0
        for line in self.p.stdout:
            if line.startswith(word):
                return nodes, ms
            if line.startswith("info depth"):
                words = line.split()
                nodes, ms = (int(words[words.index(k) + 1]) for k in ("nodes", "time"))
        raise RuntimeError(f"{self.p.args[0]} ended before it said {word}")

    def think(self, position, clock):
        """(nodes, seconds) of one move. The engine names its nodes only up to
        the last finished look, so they are its speed there times the time."""
        self.say(position)
        self.say("isready")
        self.until("readyok")
        t = time.perf_counter()
        self.say(clock)
        nodes, ms = self.until("bestmove")
        took = time.perf_counter() - t
        return (nodes / ms * 1000 * took if ms else nodes), took


def go_line(tc, ply):
    """The match's clock made CLOCK_MS long, as fastchess sends it before
    the ply-th move of a game. The engine takes the time only once a game and
    keeps the node clock itself."""
    if "/" in tc:
        moves = int(tc.split("/")[0])
        return f"go wtime {CLOCK_MS} btime {CLOCK_MS} movestogo {moves - ply // 2 % moves}"
    seconds, inc = (float(x) for x in tc.split("+"))
    inc = round(CLOCK_MS * inc / seconds)
    return f"go wtime {CLOCK_MS + inc} btime {CLOCK_MS + inc} winc {inc} binc {inc}"


def speed_ratio(a):
    """How fast `new` is, as a share of `base`, when they play: nodes a second
    over whole games, under the load of the match. Each board has both
    engines with the match's hash. They take the same seat of a recorded game
    and think in turns before each of its moves, each on its own node clock
    (at its bench speed) and with the table of its last move. So the
    positions are the same, but each spends its time on them as it does in a
    game; at equal nodes a move the ratio is up to 4% off between builds with
    different clock rules, because the opening runs slower than the endgame.
    As many boards as games, all busy until the last is done. A clock is
    played as one of CLOCK_MS, so that whole games fit: the ratio is the
    same within 1% at 10+0.1 and 60+0.6. Prints the nodes a second to charge `new`:
    the base's bench times the ratio."""
    with open(GAMES) as f:
        games = [line.split(" moves ") for line in f if not line.startswith("#")]
    seats = [(fen, moves.split()[:240], side) for side in (0, 1) for fen, moves in games]
    random.Random(1).shuffle(seats)
    count = a.seats * a.boards
    mine = [seats[(a.shard * count + i) % len(seats)] for i in range(count)]
    todo = [[] for _ in range(a.boards)]
    for seat in sorted(mine, key=lambda s: -len(s[1])):  # boards of about equal length
        min((t for t in todo if len(t) < a.seats), key=lambda t: sum(len(s[1]) for s in t)).append(seat)
    done, failed, open_boards = [], [], [a.boards]

    def board(k):
        players = []
        try:
            players += [Player(path, (nps + 500) // 1000 * a.threads, a)
                        for path, nps in ((a.new, a.new_nps), (a.base, a.base_nps))]
            turn = k
            for i in range(sys.maxsize):
                fen, moves, side = todo[k][i % a.seats]
                sums = [[0.0, 0.0], [0.0, 0.0]]
                for player in players:
                    player.say("ucinewgame")
                for ply in range(side, len(moves), 2):
                    position = f"position fen {fen} moves {' '.join(moves[:ply])}"
                    for who in (turn % 2, 1 - turn % 2):
                        nodes, took = players[who].think(position, go_line(a.tc, ply))
                        sums[who][0] += nodes
                        sums[who][1] += took
                    turn += 1
                    if i >= a.seats and not open_boards[0] or failed:
                        return
                if i < a.seats:
                    done.append(sums)
                if i == a.seats - 1:
                    with lock:
                        open_boards[0] -= 1
                    if not open_boards[0]:
                        return
        except Exception as e:
            failed.append(e)
        finally:
            for player in players:
                player.p.kill()

    lock = threading.Lock()
    start = time.monotonic()
    boards = [threading.Thread(target=board, args=(k,)) for k in range(a.boards)]
    for b in boards:
        b.start()
    for b in boards:
        b.join()
    if failed:
        sys.exit(f"speed-ratio: {failed}")
    ratio, error = ratio_of(done)
    print(f"{len(done)} seats in games, {a.boards} boards at once, Hash {a.hash}, {time.monotonic() - start:.0f} s: "
          f"new / base {ratio:.4f} +/- {error:.4f}", file=sys.stderr)
    print(round(a.base_nps * ratio))


def ratio_of(games):
    """Nodes a second of the first over those of the second, summed over
    games [[nodes, seconds], [nodes, seconds]], and the 95% margin (jackknife)."""
    total = [[sum(g[side][i] for g in games) for i in (0, 1)] for side in (0, 1)]

    def log_ratio(g=((0, 0), (0, 0))):
        (n, t), (m, u) = ((total[side][0] - g[side][0], total[side][1] - g[side][1]) for side in (0, 1))
        return math.log(n / t / (m / u))

    without = [log_ratio(g) for g in games]
    mean = sum(without) / len(without)
    error = math.sqrt(sum((x - mean) ** 2 for x in without) * (len(without) - 1) / len(without))
    ratio = math.exp(log_ratio())
    return ratio, CI95 * error * ratio


def speeds_in(text, name):
    """The games of a PGN written with nodes: head, and nodes and seconds of the
    player `name` and of the other one."""
    for game in re.split(r"\n(?=\[Event )", text):
        head, _, body = game.partition("\n\n")
        moves = re.findall(r"\{[^}]*? ([\d.]+)s, n=(\d+), nps=(\d+)", body.replace("\n", " "))
        if len(moves) < 20:
            continue
        first = (f'[White "{name}"]' in head) != bool(re.search(r'\[FEN "\S+ b ', head))
        # The nodes are those of the last finished look, so speed times time.
        sides = [[sum(float(t) * int(nps) or int(n) for t, n, nps in moves[k::2]),
                  sum(float(t) for t, _, _ in moves[k::2])] for k in (0, 1)]
        if all(t and n for n, t in sides):
            yield head, sides if first else sides[::-1]


def played(paths):
    """How fast new was in the games of these PGNs (written with nodes), as a
    share of base: (ratio, its 95% margin, the ratio charged by the node
    clock or None, games). None if they hold no nodes."""
    games, charged = [], []
    for path in paths:
        for head, sides in speeds_in(open(path, encoding="utf-8", errors="replace").read(), "new"):
            games.append(sides)
            rates = re.search(r"node clock .* new=\S+@(\d+) base=\S+@(\d+)", head)
            if rates and int(rates[1]):
                charged.append(math.log(int(rates[1]) / int(rates[2])))
    if len(games) < 2:
        return None
    return *ratio_of(games), math.exp(sum(charged) / len(charged)) if charged else None, len(games)


def speed_line(speeds):
    """One line for the results of played(), a match's shards or hosts."""
    total = sum(s[3] for s in speeds)
    ratio = math.exp(sum(s[3] * math.log(s[0]) for s in speeds) / total)
    error = math.sqrt(sum((s[3] * s[1]) ** 2 for s in speeds)) / total
    line = f"Speed in the games: new / base {ratio:.4f} +/- {error:.4f}"
    if all(s[2] for s in speeds):
        charged = math.exp(sum(s[3] * math.log(s[2]) for s in speeds) / total)
        line += f"; charged {charged:.4f}, {100 * (charged / ratio - 1):+.1f}%"
    return line


def played_cmd(a):
    speeds = [s for s in (played([p]) for p in a.pgns) if s]
    print(speed_line(speeds) if speeds else "Speed in the games: no nodes in the PGNs")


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
    defaults, are not named, nor is standard chess: another variant stands
    before the threads."""
    m = re.search(r"(?: (\d+)T)?( real)? (\d+)x(\d+)$", title)
    return int(m[3]), int(m[4]), int(m[1] or 1), "real" if m[2] else "node"


def book_of(title):
    """The book of a run, from its title; the default of its variant is not named."""
    m = re.search(r" vs \S+ book (\S+) ", title)
    return m[1] if m else BOOKS["fischerandom" if " fischerandom " in title else "standard"]


def book_played(s):
    """The book of a shard; those from before there was a choice do not say."""
    return s.get("book", BOOKS[s.get("variant", "standard")])


def kind(threads, clock, book):
    return f"{threads} thread{'s' if threads > 1 else ''}, {clock} clock, book {book}"


def dispatch(a):
    if a.real_clock and a.equal_nodes:
        sys.exit("--equal-nodes needs the node clock")
    a.book = a.book or BOOKS[a.variant]
    if ("-frc-" in a.book) != (a.variant == "fischerandom"):
        sys.exit(f"Chess960 needs a -frc- book, standard chess one without: {a.book}")
    book = os.path.join("books", a.book + ".epd")  # as this checkout has it; the run takes that of --ref
    if os.path.exists(book) and a.shards * a.pairs > (lines := sum(1 for _ in open(book))):
        over = f"{a.shards * a.pairs} pairs > {lines} lines of {a.book}: openings would repeat"
        if a.book != BOOKS[a.variant]:
            sys.exit(over)
        print(f"warning: {over}", file=sys.stderr)
    nets = {}
    for side in ("new", "base"):
        net = getattr(a, f"{side}_net")
        if net != "-" and not net.startswith("https://"):
            if not os.path.isfile(net):
                sys.exit(f"--{side}-net: {net} is neither -, an https URL nor a file")
            net = publish_net(net)
        nets[side] = net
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
    if a.rate != "games":
        fields["rate"] = a.rate
    if a.variant != "standard":
        fields["variant"] = a.variant
    if a.book != BOOKS[a.variant]:
        fields["book"] = a.book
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
                logs = [os.path.join(tmp, s, str(k), "fastchess.log") for s, k in seen.items()]
                ptnml, _, _, _, forfeits = tally(logs)
                verdict, n = decided(ptnml, a.elo0, a.elo1), sum(ptnml)
                sound = tally(logs, BROKEN)[0]
                llr = llr_pentanomial(ptnml, a.elo0, a.elo1) if n else 0.0
                print(f"{datetime.datetime.now():%H:%M} {n} of {cap} pairs {ptnml} LLR {llr:.2f}"
                      + (f", {forfeits} time losses" if forfeits else ""), flush=True)
                if sound != ptnml:
                    print(f"WARNING: {n - sum(sound)} pairs with a crash, a stall or an illegal move, counted as lost games", flush=True)
                    if verdict and decided(sound, a.elo0, a.elo1) != verdict:
                        print("without them the test has not decided this, so the match plays on", flush=True)
                        verdict = 0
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


def match_of(s, net="net"):
    """What must agree before two shards may be added up. `net` names a network:
    its address, or its digest ("net_sha256") where a shard has kept it."""
    return {"builds": (s["new"]["sha"], s["base"]["sha"]), "networks": (s["new"].get(net), s["base"].get(net)),
            "benches": (s["new"]["bench"], s["base"]["bench"]),
            "clock": s["tc"], "hash": s["hash"], "rate": s.get("rate", "bench"),
            "variant": s.get("variant", "standard")}


def same_openings(shards):
    """Two shards that were dealt the same openings, or None. A seed shuffles a book the same way in every run,
    and on the node clock the same opening at the same rates is the same pair of games: counted twice it is no new
    evidence, but the margin shrinks and the LLR grows as if it were. (Matches of n and m pairs with
    two seeds also meet on some openings, n * m / lines of the book by chance. That does no harm: in four such
    matches of ours, 609 openings, the two pairs of an opening were no more alike than any others.)"""
    for s, t in itertools.combinations(shards, 2):
        apart = t["opening_start"] - s["opening_start"]
        if (str(s["seed"]), book_played(s)) == (str(t["seed"]), book_played(t)) \
                and -t["pairs_requested"] < apart < s["pairs_requested"]:
            return s, t


def combine(a):
    if len(set(map(str, a.run_ids))) < len(a.run_ids):
        sys.exit("a run is named twice")
    shards, cap, cancelled, kinds, missing, broken, spoilt = [], 0, False, {}, [], 0, [0] * 5
    for run in a.run_ids:
        info = json.loads(gh("run", "view", str(run), "--json", "displayTitle,conclusion"))
        planned, pairs, threads, clock = plan_of(info["displayTitle"])
        # The refs, the clock and the variant stand in the title too: a shard cut
        # off before there was a setup.json says nothing else.
        what = re.sub(r"^match [^:]*: | book \S+(?= )|( \d+T)?( real)? \d+x\d+$", "", info["displayTitle"])
        kinds.setdefault(f"{what}, {kind(threads, clock, book_of(info['displayTitle']))}", f"run {run}")
        cap += planned * pairs
        cancelled |= info["conclusion"] == "cancelled"
        came = {}
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run(["gh", "run", "download", str(run), "--pattern", "shard-*", "--dir", tmp], check=True)
            for log in sorted(glob.glob(os.path.join(tmp, "shard-*", "fastchess.log"))):
                here = os.path.dirname(log)
                summary, begun = os.path.join(here, "summary.json"), os.path.join(here, "setup.json")
                broken += len(re.findall(rf"^Finished game .*(?:{BROKEN})",
                                         open(log, encoding="utf-8", errors="replace").read(), re.M))
                ptnml, w, l, d, forfeits = tally([log])
                came[int(here.rpartition("-")[2])] = sum(ptnml)
                spoilt = [n + x - y for n, x, y in zip(spoilt, ptnml, tally([log], BROKEN)[0])]
                if os.path.exists(summary):
                    shards.append(json.load(open(summary)))
                    # Shards from before there was a choice do not say.
                    how = kind(shards[-1].get("threads", 1), shards[-1].get("clock", "node"), book_played(shards[-1]))
                    kinds.setdefault(f"{what}, {how}", f"run {run} {os.path.basename(here)}")
                    continue
                if w + l + d:  # cut off while it played
                    shards.append((json.load(open(begun)) if os.path.exists(begun) else {}) |
                                  {"ptnml": ptnml, "wins": w, "losses": l, "draws": d, "games": w + l + d,
                                   "forfeits": forfeits})
        lacks = planned * pairs - sum(came.values())
        if lacks and info["conclusion"] != "cancelled":  # what a stopped match lacks, report() says
            short = [str(no) for no in range(planned) if came.get(no, 0) < pairs]
            missing.append(f"run {run} ({info['conclusion'] or 'still playing'}) lacks {lacks}, in shard{'s' * (len(short) > 1)} "
                           + ", ".join(short))
    if len(kinds) > 1:
        sys.exit("not added up, these are different matches: "
                 + "; ".join(f"{how} ({where})" for how, where in kinds.items()))
    if not shards:
        sys.exit("no games found")
    whole = [s for s in shards if "time_losses" in s]
    known = [s for s in shards if "new" in s]  # the whole ones, and those cut off that have a setup.json
    books = {s["book_sha256"]: f"run {s['run_id']} shard {s['shard']}" for s in reversed(known) if s.get("book_sha256")}
    if len(books) > 1:  # one name, but maybe not one file on every branch
        sys.exit("not added up, the book was not the same file: "
                 + "; ".join(f"SHA-256 {sha[:12]} ({where})" for sha, where in books.items()))
    for s in known[1:]:
        # The digests, unless one of the two is from before they were kept (2026-12-27).
        net = "net_sha256" if all(x[side].get("net_sha256") for x in (s, known[0]) for side in ("new", "base")) else "net"
        differ = [k for k, v in match_of(s, net).items() if v != match_of(known[0], net)[k]]
        if differ:
            sys.exit(f"not added up, these are different matches: {', '.join(differ)} of run {s['run_id']} shard {s['shard']} "
                     f"and run {known[0]['run_id']} shard {known[0]['shard']}")
    twice = same_openings(known)
    if twice:
        sys.exit(f"not added up, the same openings of {book_played(twice[0])} in the order of seed {twice[0]['seed']}: " + " and ".join(
            f"{s['opening_start']} to {s['opening_start'] + s['pairs_requested'] - 1} in run {s['run_id']} shard {s['shard']}" for s in twice)
            + ". Take one of the runs; a match that is to be added to another needs a seed of its own")
    ptnml = [sum(s["ptnml"][i] for s in shards) for i in range(5)]
    w, l, d, n = (sum(s[k] for s in shards) for k in ("wins", "losses", "draws", "games"))
    if missing:
        print(f"INCOMPLETE: {sum(ptnml)} of {cap} pairs. {'; '.join(missing)}. The result holds only if no game was the reason")
    if broken:
        sound = [x - y for x, y in zip(ptnml, spoilt)]
        print(f"WARNING: {broken} games ended by a crash, a stall or an illegal move and count as lost games; without their pairs "
              f"{sound}" + (f", LLR {llr_pentanomial(sound, a.elo0, a.elo1):.2f}" if any(sound) else ""))
    if known:
        first = known[0]
        print(f"{first['name']}: new {first['new']['ref']} ({first['new']['sha'][:10]}, net {first['new']['net']}) vs "
              f"base {first['base']['ref']} ({first['base']['sha'][:10]}, net {first['base']['net']}), "
              f"{clock} clock {first['tc']}, Hash {first['hash']}" + (f", {threads} threads" if threads > 1 else "")
              + (f", {first['variant']}" if first.get("variant", "standard") != "standard" else "")
              + (f", book {book_played(first)}" if book_played(first) not in BOOKS.values() else ""))
    else:
        print(info["displayTitle"])
    print(f"shards: {len(whole)} finished, {len(shards) - len(whole)} cut off; {sum(ptnml)} of {cap} pairs")
    print(f"Games: {n}, Wins: {w}, Losses: {l}, Draws: {d}")
    if whole:
        tl = {k: sum(s["time_losses"][k] for s in whole) for k in ("new", "base")}
        rates = {k: sorted({s[k]["node_time"] for s in whole}) for k in ("new", "base")}
        cpus = sorted({s["cpu"] for s in whole})
        print(f"Finished shards: time losses new {tl['new']} base {tl['base']}; "
              + (f"NodeTime new {rates['new']} base {rates['base']}; " if clock == "node" else "")
              + f"CPUs: {'; '.join(cpus)}")
        speeds = [s["speed_played"] for s in whole if s.get("speed_played")]
        if speeds:
            print(speed_line(speeds) + f" (rate by {first.get('rate', 'bench')})")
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
    d.add_argument("--rate", choices=("games", "bench"), default="games",
                   help="how the new side's NodeTime is measured: speed-ratio on positions from games, or its bench")
    d.add_argument("--variant", choices=BOOKS, default="standard", help="fischerandom plays Chess960")
    d.add_argument("--book", help="a file of books/ at --ref, without .epd; default MoruMori-v4, for Chess960 MoruMori-frc-v1")
    d.set_defaults(func=dispatch)

    c = sub.add_parser("combine", help="combine the shards of one or more runs")
    c.add_argument("run_ids", nargs="+")
    c.add_argument("--elo0", type=float, required=True)
    c.add_argument("--elo1", type=float, required=True)
    c.set_defaults(func=combine)

    v = sub.add_parser("watch", help="stop a running match as soon as the test has decided")
    v.add_argument("run_id")
    v.add_argument("--elo0", type=float, required=True)
    v.add_argument("--elo1", type=float, required=True)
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

    q = sub.add_parser("speed-ratio", help="nodes a second to charge the new build, given the base's")
    q.add_argument("new")
    q.add_argument("base")
    for k in ("new-nps", "base-nps", "hash", "boards"):
        q.add_argument(f"--{k}", required=True, type=int)
    q.add_argument("--tc", required=True)
    q.add_argument("--threads", type=int, default=1)
    q.add_argument("--shard", type=int, default=0, help="which seats come first")
    q.add_argument("--seats", type=int, default=3, help="seats a board, 20 to 40 seconds each")
    q.set_defaults(func=speed_ratio)

    o = sub.add_parser("played", help="how fast the two were in the games of PGNs with nodes")
    o.add_argument("pgns", nargs="+")
    o.set_defaults(func=played_cmd)

    b = sub.add_parser("setup", help="(workflow) one shard's setup.json, before its first game")
    for k in ("out", "name", "run-id", "tc", "seed", "cpu",
              "new-ref", "new-sha", "new-net", "base-ref", "base-sha", "base-net"):
        b.add_argument(f"--{k}", required=True)
    for k in ("shard", "shards", "pairs", "start", "hash", "nproc", "concurrency",
              "new-bench", "new-nps", "new-rate", "base-bench", "base-nps", "base-rate"):
        b.add_argument(f"--{k}", required=True, type=int)
    for k in ("new-net-sha256", "base-net-sha256"):  # an older workflow does not say
        b.add_argument(f"--{k}", default="")
    b.add_argument("--threads", type=int, default=1)
    b.add_argument("--clock", choices=("node", "real"), default="node")
    b.add_argument("--rate", choices=("games", "bench", "equal", "none"), default="bench")
    b.add_argument("--variant", choices=BOOKS, default="standard")
    b.add_argument("--book", required=True)
    b.add_argument("--book-sha256", required=True)
    b.set_defaults(func=setup)

    z = sub.add_parser("summarize", help="(workflow) one shard's summary.json: its setup and its results")
    for k in ("setup", "log", "pgn", "out", "seconds"):
        z.add_argument(f"--{k}", required=True)
    z.set_defaults(func=summarize)

    a = p.parse_args()
    if a.cmd in ("dispatch", "combine", "watch"):
        # gh finds the repository from the checkout this script is in.
        os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
    a.func(a)


if __name__ == "__main__":
    main()
