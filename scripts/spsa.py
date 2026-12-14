#!/usr/bin/env python3
"""Tune the search constants by playing games (SPSA).

    cargo build --release --features tune --target-dir target/tune
    scripts/spsa.py --engine target/tune/release/MoruMori-1 --iterations 1500

Each iteration nudges every parameter up or down at random, plays a batch of
game pairs between the "all nudged one way" and "all nudged the other way"
engines, and moves each parameter a little towards the side that won. The
state is saved after every iteration and the run can be resumed.

Needs fastchess on the PATH. MoruMori generates the starting positions.
"""

import argparse
import hashlib
import json
import os
import random
import re
import subprocess
import time
from datetime import datetime, timezone
from pathlib import Path

# Options the engine reports that are not search constants.
NOT_TUNABLE = {"hash", "threads", "move overhead", "evalfile", "nodetime"}
ALPHA, GAMMA = 0.602, 0.101


def engine_params(engine):
    out = subprocess.run([engine], input="uci\nquit\n", capture_output=True, text=True, timeout=30).stdout
    params = {}
    disabled = set()
    for m in re.finditer(r"option name (.+?) type spin default (-?\d+) min (-?\d+) max (-?\d+)", out):
        name, default, lo, hi = m.group(1), int(m.group(2)), int(m.group(3)), int(m.group(4))
        # Names starting with f_ are on/off feature switches, not quantities.
        if name.startswith("f_") and not default:
            disabled.add(name)
        elif name.lower() not in NOT_TUNABLE and not name.startswith("f_"):
            params[name] = {"value": float(default), "min": lo, "max": hi}
    if not params:
        raise SystemExit(f"{engine} reports no tunable options; build it with --features tune")
    for switch, weight in (("f_mat_scale", "mat_base"), ("f_cont_corr", "corr_cont"),
                           ("f_piece_corr", "corr_piece")):
        if switch in disabled:
            params.pop(weight, None)
    return params


def match_record():
    root = Path(__file__).resolve().parents[1]
    matches_dir = root / "data" / "matches"
    matches_dir.mkdir(parents=True, exist_ok=True)
    timestamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    try:
        commit = subprocess.run(
            ["git", "rev-parse", "--short", "HEAD"], cwd=root, capture_output=True, text=True
        ).stdout.strip()
    except FileNotFoundError:
        commit = ""
    return matches_dir / f"{timestamp}-{os.getpid()}-spsa.pgn", f"MoruMori-1 SPSA checkout={commit}"


def play(args, plus, minus, seed, pgn, event):
    cmd = ["fastchess"]
    for name, values in (("plus", plus), ("minus", minus)):
        cmd += ["-engine", f"cmd={args.engine}", f"name={name}"] + [f"option.{k}={v}" for k, v in values.items()]
    limit = f"nodes={args.nodes}" if args.nodes else f"tc={args.tc}"
    each = ["-each", limit, "option.Hash=16", "option.Threads=1"]
    if args.net:
        each.append(f"option.EvalFile={args.net}")
    cmd += each + [
        "-openings", f"file={args.book}", "format=epd", "order=random",
        "-games", "2", "-rounds", str(args.pairs), "-repeat",
        "-event", event, "-pgnout", f"file={pgn}", "append=true",
        "-concurrency", str(args.concurrency), "-recover", "-ratinginterval", "0", "-srand", str(seed),
    ]
    if args.affinity:
        cmd += ["-use-affinity", args.affinity]
    out = subprocess.check_output(cmd, text=True)
    m = re.findall(r"Games: (\d+), Wins: (\d+), Losses: (\d+), Draws: (\d+)", out)
    if not m:
        raise RuntimeError("could not read the match result:\n" + out[-2000:])
    games, wins, losses, draws = map(int, m[-1])
    if games != 2 * args.pairs:
        raise RuntimeError(f"incomplete match: {games} games; state not advanced")
    return wins, losses, draws


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default="target/tune/release/MoruMori-1")
    ap.add_argument("--net", help="network file for both sides (default: the engine's built-in one)")
    ap.add_argument("--iterations", type=int, default=1500)
    ap.add_argument("--pairs", type=int, default=14, help="game pairs per iteration")
    limit = ap.add_mutually_exclusive_group()
    limit.add_argument("--tc", default="3+0.03")
    limit.add_argument("--nodes", type=int, help="fixed nodes per move instead of wall time")
    ap.add_argument("--seed", type=int, default=1, help="perturbation and opening sequence")
    ap.add_argument("--concurrency", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--affinity", default=os.environ.get("AFFINITY"),
                    help="CPUs to bind the games to, as 16-31 (default: $AFFINITY; with --nodes, the line in "
                         "data/affinity-nets if it exists)")
    ap.add_argument("--state", default="data/spsa.json", help="file the run is saved to and resumed from")
    ap.add_argument("--step", type=float, default=0.05, help="final perturbation as a fraction of each range")
    ap.add_argument("--rate", type=float, default=0.002, help="final learning rate (fishtest's r_end)")
    ap.add_argument("--only", nargs="*", help="tune just these parameters")
    args = ap.parse_args()

    if args.nodes is not None and args.nodes < 1:
        ap.error("--nodes must be positive")
    if not args.affinity and args.nodes:
        # Fixed-node games do not care how fast their core is.
        cores = Path(__file__).resolve().parents[1] / "data" / "affinity-nets"
        args.affinity = cores.read_text().strip() if cores.exists() else None
    defaults = engine_params(args.engine)
    inactive = set()
    if args.nodes:
        inactive.update(name for name in defaults if name.startswith("tm_"))
    names = [n for n in defaults if n not in inactive and (not args.only or n in args.only)]
    invalid = set(args.only or []) - set(names)
    if invalid or not names:
        ap.error(f"unknown or inactive parameters: {sorted(invalid)}")

    def fingerprint(path):
        with open(path, "rb") as stream:
            return hashlib.file_digest(stream, "sha256").hexdigest()

    # Don't silently carry one network's tuning into another build or budget.
    net = args.net or os.environ.get("MORUMORI_NET")
    environment = dict(os.environ, CONC=str(args.concurrency))
    if args.net:
        environment["MORUMORI_NET"] = args.net
    args.book = subprocess.check_output(
        ["bash", Path(__file__).with_name("openings.sh"), Path(args.engine).resolve()],
        text=True, env=environment
    ).strip()
    settings = dict(engine=fingerprint(args.engine), net=fingerprint(net) if net and net != "none" else net,
                    book=fingerprint(args.book), nodes=args.nodes, tc=None if args.nodes else args.tc,
                    seed=args.seed, names=names,
                    pairs=args.pairs, step=args.step, rate=args.rate, iterations=args.iterations)
    state_path = Path(args.state)
    if state_path.exists():
        state = json.loads(state_path.read_text())
        if state.get("settings") != settings:
            ap.error("incompatible tuning state; use a new --state file for a different experiment")
        print(f"resuming at iteration {state['iteration']}")
    else:
        state = {"iteration": 0, "params": defaults, "games": 0, "settings": settings}
    params = state["params"]

    n = args.iterations
    big_a = 0.1 * n
    for p in params.values():
        # Perturbation size at the end of the run; integers need at least half a step.
        p["c_end"] = max(0.5, args.step * (p["max"] - p["min"]))
        p["c"] = p["c_end"] * n ** GAMMA
        p["a"] = args.rate * p["c_end"] ** 2 * (big_a + n) ** ALPHA

    start = time.time()
    initial_games = state["games"]
    if state["iteration"] < n:
        pgn, event = match_record()
        if args.nodes:
            event += f" nodes={args.nodes}"
    while state["iteration"] < n:
        k = state["iteration"] + 1
        rng = random.Random(f"{args.seed}:{k}")
        plus, minus, flips = {}, {}, {}
        for name in names:
            p = params[name]
            c_k = p["c"] / k ** GAMMA
            flips[name] = rng.choice((-1, 1))
            clamp = lambda v: int(min(p["max"], max(p["min"], round(v))))
            plus[name], minus[name] = clamp(p["value"] + c_k * flips[name]), clamp(p["value"] - c_k * flips[name])
        wins, losses, draws = play(args, plus, minus, rng.randrange(1 << 30), pgn, event)
        for name in names:
            p = params[name]
            c_k = p["c"] / k ** GAMMA
            a_k = p["a"] / (big_a + k) ** ALPHA
            p["value"] += a_k / c_k * (wins - losses) * flips[name]
            p["value"] = min(p["max"], max(p["min"], p["value"]))
        state["iteration"] = k
        state["games"] += wins + losses + draws
        state_path.parent.mkdir(parents=True, exist_ok=True)
        temp = state_path.with_suffix(".tmp")
        temp.write_text(json.dumps(state, indent=1))
        temp.replace(state_path)
        if k % 10 == 0 or k == n:
            rate = (state["games"] - initial_games) / max(time.time() - start, 1) * 60
            print(f"iteration {k}/{n}, {state['games']} games ({rate:.0f}/min this session)", flush=True)
            print("  " + "  ".join(f"{name}={params[name]['value']:.1f}" for name in names), flush=True)

    print("\nTuned values (paste into src/params.rs):")
    for name in names:
        print(f"    {name} = {round(params[name]['value'])}")


if __name__ == "__main__":
    main()
