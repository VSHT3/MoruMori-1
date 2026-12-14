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
import json
import os
import random
import re
import subprocess
import time
from datetime import datetime, timezone
from pathlib import Path

# Options the engine reports that are not search constants.
NOT_TUNABLE = {"hash", "threads", "move overhead", "evalfile"}
ALPHA, GAMMA = 0.602, 0.101


def engine_params(engine):
    out = subprocess.run([engine], input="uci\nquit\n", capture_output=True, text=True, timeout=30).stdout
    params = {}
    for m in re.finditer(r"option name (.+?) type spin default (-?\d+) min (-?\d+) max (-?\d+)", out):
        name, default, lo, hi = m.group(1), int(m.group(2)), int(m.group(3)), int(m.group(4))
        # Names starting with f_ are on/off feature switches, not quantities.
        if name.lower() not in NOT_TUNABLE and not name.startswith("f_"):
            params[name] = {"value": float(default), "min": lo, "max": hi}
    if not params:
        raise SystemExit(f"{engine} reports no tunable options; build it with --features tune")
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
    each = ["-each", f"tc={args.tc}", "option.Hash=16", "option.Threads=1"]
    if args.net:
        each.append(f"option.EvalFile={args.net}")
    cmd += each + [
        "-openings", f"file={args.book}", "format=epd", "order=random",
        "-games", "2", "-rounds", str(args.pairs), "-repeat",
        "-event", event, "-pgnout", f"file={pgn}", "append=true",
        "-concurrency", str(args.concurrency), "-recover", "-ratinginterval", "0", "-srand", str(seed),
    ]
    out = subprocess.run(cmd, capture_output=True, text=True).stdout
    m = re.findall(r"Games: (\d+), Wins: (\d+), Losses: (\d+), Draws: (\d+)", out)
    if not m:
        raise RuntimeError("could not read the match result:\n" + out[-2000:])
    games, wins, losses, draws = map(int, m[-1])
    return wins, losses, draws


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default="target/tune/release/MoruMori-1")
    ap.add_argument("--net", help="network file for both sides (default: the engine's built-in one)")
    ap.add_argument("--iterations", type=int, default=1500)
    ap.add_argument("--pairs", type=int, default=14, help="game pairs per iteration")
    ap.add_argument("--tc", default="3+0.03")
    ap.add_argument("--concurrency", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--state", default="data/spsa.json", help="file the run is saved to and resumed from")
    ap.add_argument("--step", type=float, default=0.05, help="final perturbation as a fraction of each range")
    ap.add_argument("--rate", type=float, default=0.002, help="final learning rate (fishtest's r_end)")
    ap.add_argument("--only", nargs="*", help="tune just these parameters")
    args = ap.parse_args()

    state_path = Path(args.state)
    if state_path.exists():
        state = json.loads(state_path.read_text())
        print(f"resuming at iteration {state['iteration']}")
    else:
        state = {"iteration": 0, "params": engine_params(args.engine), "games": 0}
    params = state["params"]
    names = [n for n in params if not args.only or n in args.only]

    n = args.iterations
    big_a = 0.1 * n
    for p in params.values():
        # Perturbation size at the end of the run; integers need at least half a step.
        p["c_end"] = max(0.5, args.step * (p["max"] - p["min"]))
        p["c"] = p["c_end"] * n ** GAMMA
        p["a"] = args.rate * p["c_end"] ** 2 * (big_a + n) ** ALPHA

    start = time.time()
    if state["iteration"] < n:
        pgn, event = match_record()
        args.book = subprocess.check_output(
            ["bash", Path(__file__).with_name("openings.sh"), Path(args.engine).resolve()], text=True
        ).strip()
    while state["iteration"] < n:
        k = state["iteration"] + 1
        plus, minus, flips = {}, {}, {}
        for name in params:
            p = params[name]
            if name not in names:
                plus[name] = minus[name] = round(p["value"])
                continue
            c_k = p["c"] / k ** GAMMA
            flips[name] = random.choice((-1, 1))
            clamp = lambda v: int(min(p["max"], max(p["min"], round(v))))
            plus[name], minus[name] = clamp(p["value"] + c_k * flips[name]), clamp(p["value"] - c_k * flips[name])
        wins, losses, draws = play(args, plus, minus, random.randrange(1 << 30), pgn, event)
        for name in names:
            p = params[name]
            c_k = p["c"] / k ** GAMMA
            a_k = p["a"] / (big_a + k) ** ALPHA
            p["value"] += a_k / c_k * (wins - losses) * flips[name]
            p["value"] = min(p["max"], max(p["min"], p["value"]))
        state["iteration"] = k
        state["games"] += wins + losses + draws
        state_path.parent.mkdir(parents=True, exist_ok=True)
        state_path.write_text(json.dumps(state, indent=1))
        if k % 10 == 0 or k == n:
            rate = state["games"] / max(time.time() - start, 1) * 60
            print(f"iteration {k}/{n}, {state['games']} games ({rate:.0f}/min this session)", flush=True)
            print("  " + "  ".join(f"{name}={params[name]['value']:.1f}" for name in names), flush=True)

    print("\nTuned values (paste into src/params.rs):")
    for name in names:
        print(f"    {name} = {round(params[name]['value'])}")


if __name__ == "__main__":
    main()
