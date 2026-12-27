#!/usr/bin/env python3
"""SPSA of the search constants on GitHub Actions (.github/workflows/spsa.yml).

  scripts/gha_spsa.py dispatch --name NAME [--ref main] [--chains 20] [--games 2400]
      [--tc 10+0.1] [--steps 3] [--r-end 0.04] [--hash 32] [--minutes 320] [--exclude "tm_soft ..."]
      [--flip 0.75 [--switches "--on f_a"]]   (a factorial of the switches instead: scripts/factorial.py)
      [--book MoruMori-v4]                    (a file of books/ on the default branch, without .epd)
      [--dry-run]                             (check the order and print it, send nothing)
  scripts/gha_spsa.py combine RUN_ID [--write]

Each runner plays its own chain of scripts/spsa.py from the defaults (own
seed, four workers, the runner's own node rate) until the time is up. In the
linear regime a chain's movement is its learning rate times the sum of its
results, so the mean of N chains of G games, each at N times a single chain's
rate, moves as far as one chain of N x G games at that rate and carries the
same noise; each chain alone wanders sqrt(N) times as far. Run `spsa.py
--games G --r-end R` with no workers to see a chain's forecast.

--steps multiplies the step of every constant in src/params.rs. Our first
four tunes played single steps and moved half of one: a chain wandered as far
as if nothing pulled it back, so a step costs only about 0.03 Elo and says
almost nothing. Replayed in a model with three times the steps they gain at
least twice as much (EXPERIMENTS.md, "Steps and gains of our tunes").

combine downloads every chain's state, prints per constant where the chains
ended on average, the spread between chains, and z = mean move / its standard
error: the spread between independent chains is a direct measure of the
noise, so |z| < 2 is indistinguishable from it. --write puts the rounded
means into src/params.rs as the new defaults. Only chains of one tune are
averaged: the same book, engine, constants, starting values, steps, schedule,
clock, hash and options.
"""

import argparse
import datetime
import glob
import json
import math
import os
import re
import shlex
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gha_match import BOOK, gh, pin  # noqa: E402
from spsa import one_book  # noqa: E402

WORKFLOW = "spsa.yml"
ROOT = Path(__file__).resolve().parents[1]


def dispatch(a):
    ref = a.ref if a.dry_run else pin(a.ref)
    if a.flip == "lean":
        import leanings
        # The rules of the commit that will play, not of this checkout, and the order as its chains will read it.
        text, player = (subprocess.run(["git", "-C", str(ROOT), "show", f"{ref}:{path}"], capture_output=True, text=True).stdout
                        for path in ("src/params.rs", "scripts/leanings.py"))
        if not text:
            sys.exit(f"{ref} is not in this repository, so its rules cannot be checked: fetch it first")
        if player != Path(leanings.__file__).read_text():
            sys.exit(f"the chains play with the scripts/leanings.py of {ref}, which is not the one here: dispatch from a checkout of {ref}")
        order = leanings.options().parse_args(["run", "--engine", "-", "--out", "-", "--sizes", a.tc, *a.switches.split()])
        leanings.sizes_of(order.sizes)
        names, *_, seats = leanings.checked(leanings.names_in(text), order, text)
        print(f"in play at {ref}: {', '.join(names)}", *(leanings.told_seat(n, *seat) for n, seat in seats.items()), sep="\n", file=sys.stderr)
    fields = {"name": a.name, "ref": ref, "chains": a.chains, "games": a.games, "tc": a.tc,
              "r_end": a.r_end, "c_scale": a.steps, "hash": a.hash, "minutes": a.minutes, "exclude": a.exclude}
    if a.flip:
        fields |= {"flip": a.flip, "switches": a.switches}
    if a.book != BOOK:
        fields["book"] = a.book
    started = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(seconds=5)
    cmd = ["workflow", "run", WORKFLOW] + (["--ref", a.lane] if a.lane else [])
    for k, v in fields.items():
        cmd += ["-f", f"{k}={v}"]
    if a.dry_run:
        print("nothing is sent: gh " + shlex.join(cmd))
        return
    gh(*cmd)
    # The dispatch API returns no id; find the run by its title.
    for _ in range(30):
        time.sleep(3)
        runs = json.loads(gh("run", "list", "--workflow", WORKFLOW, "--event", "workflow_dispatch", "--limit", "20",
                             "--json", "databaseId,displayTitle,createdAt,url"))
        for r in runs:
            created = datetime.datetime.fromisoformat(r["createdAt"].replace("Z", "+00:00"))
            if created >= started and r["displayTitle"].startswith(f"spsa {a.name}:"):
                print(r["url"], file=sys.stderr)
                print(r["databaseId"])
                return
    sys.exit(f"dispatched, but the run did not show up; see `gh run list --workflow {WORKFLOW}`")


def tune_of(settings):
    """What the chains of one tune share: everything but the binary, which each runner builds for its CPU,
    the runner's node rate, and the seed."""
    fixed = {k: v for k, v in settings["fixed"].items() if k != "EvalFile"}  # a path; `net` is the file
    if "NodeTime" in fixed:
        fixed["NodeTime"] = "the runner's"
    return {k: v for k, v in settings.items() if k not in ("engine", "seed", "fixed")} | {"options": fixed}


def combine(a):
    if len(set(map(str, a.run_ids))) < len(a.run_ids):
        sys.exit("a run is named twice")
    chains, benches, books = [], {}, {}
    for run in a.run_ids:
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run(["gh", "run", "download", str(run), "--pattern", "chain-*", "--dir", tmp], check=True)
            for path in sorted(glob.glob(os.path.join(tmp, "chain-*", "spsa.json"))):
                state = json.load(open(path))
                if state["pairs"]:
                    chains.append(state)
                    bench = Path(path).with_name("bench.txt")
                    if bench.exists():
                        benches.setdefault(bench.read_text().split()[0], []).append(f"run {run} {bench.parent.name}")
                    books.setdefault(state["settings"]["book"], f"run {run} {os.path.basename(os.path.dirname(path))}")
    if len(chains) < 2:
        sys.exit(f"{len(chains)} chains with games; need at least two")
    book = one_book(books)
    names = chains[0]["settings"]["names"]
    # Each runner builds for its own CPU, so the binaries differ; the constants must not.
    if any(c["settings"]["names"] != names for c in chains):
        sys.exit("chains tuned different constants")
    tunes = [tune_of(c["settings"]) for c in chains]
    differ = sorted({k for t in tunes for k in t.keys() | tunes[0].keys() if t.get(k) != tunes[0].get(k)})
    if differ:  # the mean would be laid on the first chain's start and step, whichever that is
        sys.exit(f"not averaged, these chains are of different tunes: other {', '.join(differ)}")
    if len({c["settings"]["seed"] for c in chains}) < len(chains):
        sys.exit("not averaged, two chains have one seed: the same draws twice")
    if len(benches) > 1:
        sys.exit("chains with different benches, so not one engine: "
                 + "; ".join(f"{nodes} in {where[0]} and {len(where) - 1} more" for nodes, where in benches.items()))
    n = len(chains)
    games = [c["games"] for c in chains]
    w, l, d = (sum(c[k] for c in chains) for k in ("wins", "losses", "draws"))
    s = chains[0]["settings"]
    print(f"{n} chains, {sum(games)} games ({min(games)}-{max(games)} per chain, of {s['games']} scheduled), "
          f"+{w} -{l} ={d}; {s['tc']} node clock, r_end {s['r_end']}, Hash {s['hash']}, book {book}")
    short = [g for g in games if 2 * g < sorted(games)[n // 2]]
    if short:
        print(f"WARNING: {len(short)} chains broke off early, after {', '.join(map(str, sorted(short)))} games, and count as much as the others")
    for nodes, where in benches.items():
        print(f"bench {nodes} in {len(where)} chains; the commit that was tuned must have the same")
    print("steps: the ones the run played, --steps times those in src/params.rs")
    print(f"\n{'name':<18}{'start':>8}{'mean':>9}{'steps':>7}{'sd':>7}{'z':>6}")
    new = {}
    for name in names:
        p0 = chains[0]["params"][name]
        moves = [(c["params"][name]["theta"] - c["params"][name]["start"]) / p0["c_end"] for c in chains]
        mean = sum(moves) / n
        sd = math.sqrt(sum((m - mean) ** 2 for m in moves) / (n - 1))
        z = mean / (sd / math.sqrt(n)) if sd > 0 else 0.0
        value = min(p0["max"], max(p0["min"], round(p0["start"] + mean * p0["c_end"])))
        new[name] = value
        flag = " *" if abs(z) >= 2.5 else ""
        print(f"{name:<18}{p0['start']:>8}{p0['start'] + mean * p0['c_end']:>9.1f}{mean:>+7.1f}{sd:>7.1f}{z:>+6.1f}{flag}")
    changed = {k: v for k, v in new.items() if v != chains[0]["params"][k]["start"]}
    print(f"\n{len(changed)} of {len(names)} constants change when rounded:")
    print(" ".join(f"{k}={v}" for k, v in changed.items()))
    if a.write:
        path = ROOT / "src" / "params.rs"
        text = path.read_text()
        for k, v in changed.items():
            text, count = re.subn(rf"(\n\s*{k} = )-?\d+,", rf"\g<1>{v},", text)
            if count != 1:
                sys.exit(f"{k}: found {count} definitions in src/params.rs")
        path.write_text(text)
        print(f"wrote {len(changed)} defaults into {path}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    d = sub.add_parser("dispatch")
    d.add_argument("--name", required=True)
    d.add_argument("--ref", default="main")
    d.add_argument("--chains", type=int, default=20)
    d.add_argument("--games", type=int, default=2400, help="games per chain (its schedule)")
    d.add_argument("--tc", default="10+0.1")
    d.add_argument("--steps", default="3", help="multiplies every constant's step (spsa.py --c-scale)")
    d.add_argument("--r-end", default="0.04", help="each chain's final learning rate")
    d.add_argument("--hash", type=int, default=32)
    d.add_argument("--minutes", type=int, default=320)
    d.add_argument("--exclude", default="tm_soft tm_share tm_travel")
    d.add_argument("--flip", help="play the switches of scripts/factorial.py, each differing with this chance; or lean: scripts/leanings.py, --tc nodes:share,...")
    d.add_argument("--lane", help="branch whose workflow and books to run (default: the default branch)")
    d.add_argument("--switches", default="", help='with --flip: "--on f_a,f_b --out-of-play f_c"')
    d.add_argument("--dry-run", action="store_true", help="check the order and print it, send nothing")
    d.add_argument("--book", default=BOOK, help="a file of books/ on the default branch, without .epd")
    c = sub.add_parser("combine")
    c.add_argument("run_ids", nargs="+")
    c.add_argument("--write", action="store_true", help="put the rounded means into src/params.rs")
    a = ap.parse_args()
    {"dispatch": dispatch, "combine": combine}[a.cmd](a)


if __name__ == "__main__":
    main()
