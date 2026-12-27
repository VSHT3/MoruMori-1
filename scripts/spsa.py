#!/usr/bin/env python3
"""Tune the search constants by self-play (SPSA, as fishtest and OpenBench do it).

    MORUMORI_BUNDLE=$PWD/nets/x.nnue \\
        cargo build --release --features tune --target-dir target/tune
    scripts/spsa.py --engine target/tune/release/MoruMori-1 --cpus 16-31 --games 60000

Every point of the run perturbs every constant at once by +/- c_k (a random
sign per constant), plays a few game pairs between the "plus" and the
"minus" engine on our own openings (each opening with both colours), and
moves each constant by R_k * c_k * (wins - losses) * sign. c_k and R_k fall
over the run to their final values c_end (the `step` of each constant in
src/params.rs) and r_end. One worker per CPU plays its own point and the
result is applied as soon as it arrives (fishtest's asynchronous scheme), so
no core waits for the slowest game of a batch.

Default limit is the node clock: both sides are the same binary, so one rate
(`--node-time`, nodes per millisecond) turns 3+0.03 into a fixed amount of
search that no other load on the machine can change. `--nodes N` plays a
fixed number of nodes per move instead (no time-management constants then).

The state is written after every point and the run resumes where it stopped
when started again with the same settings (the CPU list and the remote hosts
may change). Next to the state file, `<state>.csv` holds one row per point:
the trajectory of every constant. `--report` prints where each constant
started, where it is, how far it moved in steps, and a z-score that compares
the movement with what the same results would have produced by chance (the
signs are independent of the results for a constant that does not matter, so
under that hypothesis the movement is a sum of known terms with random
signs). |z| < 2 is indistinguishable from noise.

Needs fastchess on the PATH (and on each remote host).
"""

import argparse
import hashlib
import itertools
import json
import math
import os
import random
import re
import shlex
import signal
import subprocess
import sys
import tempfile
import threading
import time
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ALPHA, GAMMA, A_RATIO = 0.602, 0.101, 0.1
# Constants whose idea is behind a switch: tuned only with the switch on.
GATED = {"corr_piece": "f_piece_corr"}
ADJUDICATION = ["-resign", "movecount=3", "score=600", "-draw", "movenumber=34", "movecount=8", "score=20"]


def parse_cpus(text):
    cpus = []
    for part in filter(None, (text or "").split(",")):
        lo, _, hi = part.partition("-")
        cpus += range(int(lo), int(hi or lo) + 1)
    return cpus


def one_game_a_group(cpus, threads):
    """Groups of as many CPUs as an engine has threads: only one side of a game thinks at a time."""
    if len(cpus) < threads:
        sys.exit(f"{threads} threads need {threads} CPUs, here are {len(cpus)}")
    return [",".join(map(str, cpus[i:i + threads])) for i in range(0, len(cpus) - threads + 1, threads)]


def engine_params(engine):
    out = subprocess.run([engine], input="uci\nquit\n", capture_output=True, text=True, timeout=60).stdout
    options = {}
    for m in re.finditer(r"option name (\S+) type spin default (-?\d+) min (-?\d+) max (-?\d+)", out):
        options[m.group(1)] = dict(default=int(m.group(2)), min=int(m.group(3)), max=int(m.group(4)))
    steps = {m.group(1): float(m.group(2)) for m in re.finditer(r"info string spsa (\S+) step ([\d.]+)", out)}
    if not steps:
        raise SystemExit(f"{engine} reports no tunable constants; build it with --features tune")
    return options, steps


def fingerprint(path):
    with open(path, "rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def one_book(played):
    """The name of the book of all chains, given {fingerprint: where it was played}. A run notes only
    the fingerprint. Two books are two measures, so two of them end the program."""
    names = {fingerprint(path): path.stem for path in (ROOT / "books").glob("*.epd")}
    known = [names.get(sha, f"SHA-256 {sha[:12]}, not in books/") for sha in played]
    if len(known) > 1:
        sys.exit("not added up, these were played on different books: "
                 + "; ".join(f"{name} ({where})" for name, where in zip(known, played.values())))
    return known[0]


def schedule(n_pairs, k, a, c):
    """c_k and R_k * c_k (the move per unit of wins - losses) at pair index k."""
    big_a = A_RATIO * n_pairs
    c_k = c / (k + 1) ** GAMMA
    return c_k, a / (big_a + k + 1) ** ALPHA / c_k


def forecast(n_pairs, pairs, r_end, pair_var=1.0):
    """Noise and signal of a run, in final steps (c_end), for any constant."""
    big_a, noise, signal_ = A_RATIO * n_pairs, 0.0, 0.0
    for k in range(0, n_pairs, pairs):
        ck = (n_pairs / (k + 1)) ** GAMMA              # c_k / c_end
        gain = r_end * ((big_a + n_pairs) / (big_a + k + 1)) ** ALPHA / ck   # R_k c_k / c_end
        noise += gain ** 2 * pairs * pair_var
        # A constant whose +c_end is worth 1 Elo: plus and minus differ by 2 ck Elo,
        # and a pair's expected wins - losses is that times ln(10) / 400.
        signal_ += gain * pairs * 2 * ck * math.log(10) / 400
    return math.sqrt(noise), signal_


class Host:
    """Where a worker plays: this machine or one reached over ssh."""

    def __init__(self, name, engine, book, cpus, ssh=None):
        self.name, self.engine, self.book, self.cpus, self.ssh = name, engine, book, cpus, ssh

    def command(self, cpu, nice, argv):
        argv = (["taskset", "-c", str(cpu)] if cpu is not None else []) + (["nice", "-n", str(nice)] if nice else []) + argv
        if self.ssh:
            # The remote login shell may be fish: quote every word, use nothing else.
            return ["ssh", "-o", "BatchMode=yes", "-tt", self.ssh, " ".join(shlex.quote(a) for a in argv)]
        return argv


def bench_nodes(text):
    m = re.search(r"(\d+) nodes \d+ nps", text)
    return int(m.group(1)) if m else None


def remote_host(spec, book, n_book, local_bench):
    """`user@host:CPUS:ENGINE`: copy the book there and check the engine plays as ours does."""
    ssh, cpus, engine = spec.split(":", 2)
    remote_book = f"/tmp/morumori-spsa-{fingerprint(book)[:16]}.epd"
    subprocess.run(["scp", "-q", "-o", "BatchMode=yes", book, f"{ssh}:{remote_book}"], check=True)
    # The remote login shell may be fish: plain commands, pipes and redirections only.
    out = subprocess.run(["ssh", "-o", "BatchMode=yes", ssh, f"printf 'uci\\nquit\\n' | {shlex.quote(engine)}; "
                          f"nice -n 10 {shlex.quote(engine)} bench; which fastchess; wc -l < {remote_book}"],
                         capture_output=True, text=True, timeout=600).stdout
    lines = out.split()
    if not lines or not lines[-1].isdigit() or int(lines[-1]) != n_book or "fastchess" not in out:
        raise SystemExit(f"{ssh}: no fastchess, or the opening book did not arrive")
    # Same commit and network on another CPU: the search must be identical, node for node.
    if bench_nodes(out) != local_bench:
        raise SystemExit(f"{ssh}: bench {bench_nodes(out)} nodes, here {local_bench}: not the same engine")
    return Host(ssh, engine, remote_book, parse_cpus(cpus), ssh), out


def play(host, cpu, args, point, pgn, config):
    """One point: `args.pairs` game pairs from consecutive openings."""
    opts = [f"option.{k}={v}" for k, v in args.fixed.items()]
    cmd = ["fastchess"]
    for side in ("plus", "minus"):
        cmd += ["-engine", f"cmd={host.engine}", f"name={side}"] + [f"option.{k}={v}" for k, v in point[side].items()]
    limit = [f"nodes={args.nodes}"] if args.nodes else [f"tc={args.tc}", f"timemargin={args.timemargin}"]
    cmd += ["-each", *limit, f"option.Hash={args.hash}", *([] if "Threads" in args.fixed else ["option.Threads=1"]), *opts,
            "-openings", f"file={host.book}", "format=epd", "order=sequential", f"start={point['opening']}",
            "-games", "2", "-rounds", str(args.pairs), "-repeat", *ADJUDICATION,
            "-concurrency", "1", "-recover", "-ratinginterval", "0", "-srand", str(point["k"] + 1),
            "-config", f"outname={config}"]
    if pgn:
        cmd += ["-pgnout", f"file={pgn}", "append=true", "nodes=true", "nps=true"]
    return host.command(cpu, args.nice, cmd)


def parse_result(out, pairs):
    m = re.findall(r"Games: (\d+), Wins: (\d+), Losses: (\d+), Draws: (\d+)", out)
    if not m:
        raise RuntimeError("could not read the match result:\n" + out[-2000:])
    games, wins, losses, draws = map(int, m[-1])
    if games != 2 * pairs:
        raise RuntimeError(f"incomplete match ({games} games):\n" + out[-2000:])
    # Under a node clock nobody should lose on time, crash or stall.
    odd = [line for line in out.splitlines() if line.startswith("Finished game")
           and re.search(r"time|disconnect|illegal|stall|crash", line, re.I)]
    return wins, losses, draws, odd


class Tuner:
    def __init__(self, args, state, state_path, names):
        self.args, self.state, self.path, self.names = args, state, state_path, names
        # Reentrant: `timeout` signals the process and then its group, so a
        # second TERM can interrupt `halt` in the thread that holds the lock.
        self.lock = threading.RLock()
        self.claimed = state["pairs"]
        self.stop = threading.Event()
        self.procs = set()
        self.error = None
        self.session_start, self.session_games = time.time(), 0
        self.csv = state_path.with_suffix(".csv")
        if not self.csv.exists():
            self.csv.write_text(",".join(["time", "pairs", "games", "wins", "losses", "draws"] + names) + "\n")

    def next_point(self):
        """Claim the next pair indices and build the two engines' values."""
        args, params = self.args, self.state["params"]
        with self.lock:
            if self.claimed >= self.state["n_pairs"] or self.stop.is_set():
                return None
            k = self.claimed
            self.claimed += args.pairs
            rng = random.Random(f"{args.seed}:{k}")
            point = {"k": k, "plus": {}, "minus": {}, "move": {}, "flip": {},
                     "opening": rng.randrange(self.state["book_lines"] - args.pairs + 1) + 1}
            for name in self.names:
                p = params[name]
                c_k, move = schedule(self.state["n_pairs"], k, p["a"], p["c"])
                flip = rng.choice((-1, 1))
                point["flip"][name], point["move"][name] = flip, move
                for side, sign in (("plus", 1), ("minus", -1)):
                    v = min(p["max"], max(p["min"], p["theta"] + sign * flip * c_k))
                    # Stochastic rounding (fishtest): unbiased for any c_k.
                    point[side][name] = min(p["max"], math.floor(v + rng.random()))
            return point

    def apply(self, point, wins, losses, draws, odd):
        st, params = self.state, self.state["params"]
        result = wins - losses
        with self.lock:
            for name in self.names:
                p = params[name]
                d = point["move"][name] * result * point["flip"][name]
                p["theta"] = min(p["max"], max(p["min"], p["theta"] + d))
                p["drift"] += d
                p["var"] += (point["move"][name] * result) ** 2
            st["pairs"] += self.args.pairs
            st["games"] += wins + losses + draws
            st["wins"] += wins
            st["losses"] += losses
            st["draws"] += draws
            st["pair_sq"] += result ** 2
            st["points"] += 1
            st["odd"] += len(odd)
            self.session_games += wins + losses + draws
            temp = self.path.with_suffix(".tmp")
            temp.write_text(json.dumps(st, indent=1))
            temp.replace(self.path)
            with self.csv.open("a") as f:
                f.write(",".join(map(str, [round(time.time()), st["pairs"], st["games"], st["wins"], st["losses"],
                                           st["draws"]] + [round(params[n]["theta"], 3) for n in self.names])) + "\n")
            for line in odd:
                print("warning: " + line, file=sys.stderr, flush=True)
            if st["points"] % self.args.print_every == 0 or st["pairs"] >= st["n_pairs"]:
                hours = max(time.time() - self.session_start, 1) / 3600
                print(f"{datetime.now():%H:%M:%S} pairs {st['pairs']}/{st['n_pairs']}  games {st['games']} "
                      f"(+{st['wins']} -{st['losses']} ={st['draws']}, {self.session_games / hours:.0f}/h)",
                      flush=True)
                print("  " + "  ".join(f"{n}={params[n]['theta']:.1f}" for n in self.names), flush=True)

    def worker(self, host, cpu, slot):
        config = Path(tempfile.gettempdir()) / f"morumori-spsa-{os.getpid()}-{slot}.json"
        pgn = None
        if self.args.pgn and not host.ssh:
            pgn = f"{self.args.pgn}-{slot}.pgn"
        while not self.stop.is_set():
            point = self.next_point()
            if point is None:
                return
            cmd = play(host, cpu, self.args, point, pgn, config)
            try:
                # ssh exits with 255 when the connection fails (a changed home IP, a dropped link):
                # retry the same point every minute instead of ending the whole run.
                for attempt in itertools.count(1):
                    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                                            stdin=subprocess.DEVNULL, preexec_fn=die_with_parent)
                    with self.lock:
                        self.procs.add(proc)
                    out, _ = proc.communicate()
                    with self.lock:
                        self.procs.discard(proc)
                    if self.stop.is_set():
                        return
                    if proc.returncode == 255 and host.ssh:
                        if attempt == 1 or attempt % 30 == 0:
                            last = out.strip().splitlines()[-1][:200] if out.strip() else ""
                            print(f"warning: {host.name} cpu {cpu}: ssh failed (attempt {attempt}), retrying: {last}",
                                  file=sys.stderr, flush=True)
                        if self.stop.wait(60):
                            return
                        continue
                    break
                if proc.returncode:
                    raise RuntimeError(f"fastchess exited with {proc.returncode}:\n" + out[-2000:])
                self.apply(point, *parse_result(out, self.args.pairs))
            except Exception as e:  # stop the whole run; the state holds every finished point
                with self.lock:
                    self.error = self.error or f"{host.name} cpu {cpu}: {e}"
                self.halt()
                return

    def told(self, *_):
        """SIGTERM. `timeout` sends it twice, and a second halt() inside the first would wait for its locks."""
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        self.halt()

    def halt(self):
        self.stop.set()
        with self.lock:
            for proc in self.procs:
                proc.terminate()


def die_with_parent():
    """Linux: fastchess (and with it the engines) ends when the tuner is killed."""
    try:
        import ctypes
        ctypes.CDLL("libc.so.6").prctl(1, signal.SIGTERM)  # PR_SET_PDEATHSIG
    except OSError:
        pass


def spark(values, width=24):
    if len(values) < 2:
        return ""
    picks = [values[round(i * (len(values) - 1) / (width - 1))] for i in range(width)]
    lo, hi = min(picks), max(picks)
    bars = "▁▂▃▄▅▆▇█"
    return "".join(bars[0 if hi == lo else round((v - lo) / (hi - lo) * 7)] for v in picks)


def report(state, path, opts_only=False):
    params, names = state["params"], state["settings"]["names"]
    if opts_only:
        print(" ".join(f"option.{n}={round(params[n]['theta'])}" for n in names))
        return
    rows = []
    csv = path.with_suffix(".csv")
    if csv.exists():
        lines = csv.read_text().splitlines()
        header = lines[0].split(",")
        rows = [dict(zip(header, line.split(","))) for line in lines[1:]]
    st = state
    print(f"{st['pairs']}/{st['n_pairs']} pairs, {st['games']} games: +{st['wins']} -{st['losses']} ={st['draws']}, "
          f"{st['odd']} odd endings; mean (wins - losses)^2 per point {st['pair_sq'] / max(st['points'], 1):.2f}")
    noise, sig = forecast(st["n_pairs"], st["settings"]["pairs"], st["settings"]["r_end"],
                          st["pair_sq"] / max(st["points"], 1) / st["settings"]["pairs"] if st["points"] else 1.0)
    print(f"whole run: noise sd {noise:.2f} steps; a constant whose step is worth 1 Elo moves {sig:.2f} steps\n")
    print(f"{'name':<18}{'start':>8}{'now':>9}{'steps':>7}{'z':>6}  trajectory")
    for n in names:
        p = params[n]
        moved = (p["theta"] - p["start"]) / p["c_end"]
        z = p["drift"] / math.sqrt(p["var"]) if p["var"] > 0 else 0.0
        traj = spark([float(r[n]) for r in rows if n in r]) if rows else ""
        flag = " *" if abs(z) >= 2.5 else ""
        print(f"{n:<18}{p['start']:>8}{p['theta']:>9.1f}{moved:>+7.1f}{z:>+6.1f}  {traj}{flag}")
    print("\nsrc/params.rs values (rounded):")
    for n in names:
        print(f"    {n} = {round(params[n]['theta'])}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default="target/tune/release/MoruMori-1")
    ap.add_argument("--net", help="EvalFile for both sides (default: the network built into the engine)")
    ap.add_argument("--games", type=int, default=60000, help="total games of the run (sets the schedule)")
    ap.add_argument("--pairs", type=int, default=2, help="game pairs per point (default 2)")
    ap.add_argument("--tc", default="3+0.03", help="clock, on the node clock unless --node-time 0")
    ap.add_argument("--node-time", type=int, default=4000,
                    help="node clock rate, nodes per millisecond, the same for both sides (0: wall clock)")
    ap.add_argument("--threads", type=int, default=1,
                    help="search threads of each side: a game takes as many CPUs, --node-time is still that of one thread")
    ap.add_argument("--timemargin", type=int, default=120000,
                    help="fastchess's per-move grace in ms; the node clock is kept by the engine itself")
    ap.add_argument("--nodes", type=int, help="fixed nodes per move instead of a clock")
    ap.add_argument("--hash", type=int, default=16)
    ap.add_argument("--option", action="append", default=[], metavar="NAME=VALUE",
                    help="fixed UCI option for both sides, e.g. f_killer=0 (repeatable)")
    ap.add_argument("--only", nargs="*", help="tune just these constants")
    ap.add_argument("--exclude", nargs="*", default=[], help="leave these constants at their values")
    ap.add_argument("--start", action="append", default=[], metavar="NAME=VALUE",
                    help="start a constant elsewhere than its default (validation)")
    ap.add_argument("--r-end", type=float, default=0.002, help="final learning rate (fishtest/OpenBench 0.002)")
    ap.add_argument("--c-scale", type=float, default=1.0, help="multiply every step (c_end) by this")
    ap.add_argument("--seed", type=int, default=1, help="perturbations and openings")
    ap.add_argument("--cpus", default=os.environ.get("AFFINITY"),
                    help="CPUs for the workers, one game at a time each, as 16-31 (default: $AFFINITY, "
                         "else data/affinity-nets, else every CPU)")
    ap.add_argument("--concurrency", type=int, help="workers on this machine (default: one per CPU)")
    ap.add_argument("--nice", type=int, default=10)
    ap.add_argument("--remote", action="append", default=[], metavar="USER@HOST:CPUS:ENGINE",
                    help="also play on another machine over ssh (its own build of the same commit)")
    ap.add_argument("--state", default="data/spsa.json", help="file the run is saved to and resumed from")
    ap.add_argument("--pgn", default="auto", help="PGN prefix (default data/matches/<time>-spsa; 'none' for none)")
    ap.add_argument("--print-every", type=int, default=20, help="print every this many points")
    ap.add_argument("--report", action="store_true", help="print the state of the run and exit")
    ap.add_argument("--opts", action="store_true", help="with --report: print the values as fastchess options")
    args = ap.parse_args()

    state_path = Path(args.state)
    if args.report:
        report(json.loads(state_path.read_text()), state_path, args.opts)
        return

    if args.nodes is not None and args.nodes < 1:
        ap.error("--nodes must be positive")
    args.fixed = dict(kv.split("=", 1) for kv in args.option)
    if args.net:
        args.fixed["EvalFile"] = str(Path(args.net).resolve())
    if args.threads < 1:
        ap.error("--threads must be positive")
    if args.threads > 1:
        # The engine's node clock counts the nodes of all its threads.
        args.node_time *= args.threads
        args.fixed["Threads"] = str(args.threads)
    if args.nodes is None and args.node_time:
        args.fixed["NodeTime"] = str(args.node_time)
    args.engine = str(Path(args.engine).resolve())

    options, steps = engine_params(args.engine)
    if set(args.exclude) - set(steps):
        ap.error(f"--exclude: no such constants: {sorted(set(args.exclude) - set(steps))}")
    on = {k for k, v in args.fixed.items() if v not in ("0", "")}
    names = [n for n in steps
             # A gated constant named in --only with its switch off changes nothing: a placebo.
             if (n not in GATED or GATED[n] in on or n in (args.only or []))
             and not (args.nodes and n.startswith("tm_"))     # time management only on a clock
             # Of a constant with another value for several threads, the one that is played.
             and not (n.endswith("_several") if args.threads == 1 else n + "_several" in steps)
             and n not in args.fixed and n not in args.exclude
             and (not args.only or n in args.only)]
    invalid = set(args.only or []) - set(names)
    if invalid or not names:
        ap.error(f"unknown or inactive constants: {sorted(invalid)}")
    starts = {n: options[n]["default"] for n in names}
    for kv in args.start:
        n, v = kv.split("=", 1)
        if n not in starts:
            ap.error(f"--start: {n} is not tuned in this run")
        starts[n] = int(v)

    env = dict(os.environ, CONC="1")
    if args.net:
        env["MORUMORI_NET"] = args.fixed["EvalFile"]
    book = subprocess.check_output(["bash", str(ROOT / "scripts" / "openings.sh"), args.engine],
                                   text=True, env=env).strip()
    book_lines = sum(1 for line in open(book) if line.strip())

    n_pairs = args.games // 2
    settings = dict(engine=fingerprint(args.engine), net=fingerprint(args.net) if args.net else None,
                    book=fingerprint(book), nodes=args.nodes, tc=None if args.nodes else args.tc,
                    fixed=args.fixed, hash=args.hash, seed=args.seed, names=names, starts=starts,
                    steps={n: steps[n] * args.c_scale for n in names}, games=args.games, pairs=args.pairs,
                    r_end=args.r_end)
    if state_path.exists():
        state = json.loads(state_path.read_text())
        if state.get("settings") != settings:
            ap.error("incompatible tuning state; use a new --state file for a different experiment")
        print(f"resuming at pair {state['pairs']} of {state['n_pairs']}")
    else:
        params = {}
        for n in names:
            o, c_end = options[n], steps[n] * args.c_scale
            a = args.r_end * c_end ** 2 * (A_RATIO * n_pairs + n_pairs) ** ALPHA
            params[n] = dict(start=starts[n], theta=float(starts[n]), min=o["min"], max=o["max"], c_end=c_end,
                             c=c_end * n_pairs ** GAMMA, a=a, drift=0.0, var=0.0)
        state = dict(settings=settings, n_pairs=n_pairs, book_lines=book_lines, params=params, pairs=0, games=0,
                     wins=0, losses=0, draws=0, points=0, pair_sq=0, odd=0)
        state_path.parent.mkdir(parents=True, exist_ok=True)
        state_path.write_text(json.dumps(state, indent=1))

    cpus = parse_cpus(args.cpus)
    if not cpus and (ROOT / "data" / "affinity-nets").exists():
        cpus = parse_cpus((ROOT / "data" / "affinity-nets").read_text().strip())
    if args.threads > 1:
        cpus = one_game_a_group(cpus or list(range(os.cpu_count() or 1)), args.threads)
    local = Host("local", args.engine, book, cpus or [None] * (os.cpu_count() or 1))
    slots = [(local, cpu) for cpu in local.cpus[:len(local.cpus) if args.concurrency is None else args.concurrency]]
    local_bench = None
    for spec in args.remote:
        if local_bench is None:
            local_bench = bench_nodes(subprocess.run([args.engine, "bench"], capture_output=True, text=True).stdout)
        host, out = remote_host(spec, book, book_lines, local_bench)
        remote_steps = {m.group(1): float(m.group(2)) for m in re.finditer(r"info string spsa (\S+) step ([\d.]+)", out)}
        if remote_steps != steps:
            raise SystemExit(f"{host.name}: its engine has other tunable constants than {args.engine}")
        slots += [(host, cpu) for cpu in (one_game_a_group(host.cpus, args.threads) if args.threads > 1 else host.cpus)]

    if args.pgn == "auto":
        stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
        (ROOT / "data" / "matches").mkdir(parents=True, exist_ok=True)
        args.pgn = str(ROOT / "data" / "matches" / f"{stamp}-{os.getpid()}-spsa")
    elif args.pgn == "none":
        args.pgn = None

    noise, sig = forecast(n_pairs, args.pairs, args.r_end)
    print(f"{len(names)} constants, {n_pairs} pairs in points of {args.pairs}, "
          f"{'nodes=%d' % args.nodes if args.nodes else args.tc + (' node clock %d/ms' % args.node_time if args.node_time else ' wall clock')}, "
          f"{'%d threads a side, ' % args.threads if args.threads > 1 else ''}"
          f"{len(slots)} workers ({', '.join(sorted({h.name for h, _ in slots}))})")
    print(f"expected over the run: noise sd {noise:.2f} steps; a constant whose step is worth 1 Elo moves "
          f"{sig:.2f} steps", flush=True)

    tuner = Tuner(args, state, state_path, names)
    signal.signal(signal.SIGTERM, tuner.told)
    threads = [threading.Thread(target=tuner.worker, args=(h, cpu, i), daemon=True) for i, (h, cpu) in enumerate(slots)]
    for t in threads:
        t.start()
    try:
        while any(t.is_alive() for t in threads):
            for t in threads:
                t.join(0.5)
    except KeyboardInterrupt:
        tuner.halt()
        print("\ninterrupted; the state holds every finished point", file=sys.stderr)
        sys.exit(130)
    if tuner.error:
        print(f"stopped: {tuner.error}", file=sys.stderr)
        sys.exit(1)
    if tuner.stop.is_set():
        sys.exit(143)
    print()
    report(state, state_path)


if __name__ == "__main__":
    main()
