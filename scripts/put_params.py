#!/usr/bin/env python3
"""Put tuned constants into src/params.rs by name.

  scripts/gha_spsa.py combine RUN_ID > a.txt
  scripts/put_params.py a.txt            check, and show what would change
  scripts/put_params.py a.txt --write    and write it
  scripts/put_params.py a.txt --several [--write]    as values for more than one thread, one thread unchanged

Reads the table `gha_spsa.py combine` prints (the mean column, rounded), or
any text holding `name=value`. The branch may differ from the one that was
tuned: names it no longer has, and values outside its ranges, are reported.
Then the rules that single ranges cannot express are checked over all
constants, and a value that breaks one is moved to the nearest that does not.
"""

import re
import sys
from pathlib import Path

PARAMS = Path(__file__).resolve().parents[1] / "src" / "params.rs"
DEFINITION = re.compile(r"\n    (\w+) = (-?\d+), (-?\d+), (-?\d+)")


def read(text):
    table = re.findall(r"^(\w+)\s+-?\d+\s+(-?\d+\.\d+)\s+[+-]\d+\.\d+\s", text, re.M)
    if table:
        return {k: round(float(v)) for k, v in table}
    return {k: int(v) for k, v in re.findall(r"\b([a-z]\w*)=(-?\d+)\b", text)}


def main():
    several = "--several" in sys.argv
    args = [a for a in sys.argv[1:] if a not in ("--write", "--several")]
    if len(args) != 1:
        sys.exit(__doc__)
    tuned = read(Path(args[0]).read_text())
    if not tuned:
        sys.exit("no constants found in the input")
    source = PARAMS.read_text()
    known = {k: tuple(map(int, v)) for k, *v in DEFINITION.findall(source)}
    new = {k: v[0] for k, v in known.items()}
    for name, value in tuned.items():
        if name not in known:
            print(f"! {name}={value}: not in this branch, left out")
            continue
        _, low, high = known[name]
        new[name] = min(high, max(low, value))
        if new[name] != value:
            print(f"! {name}={value}: outside {low}..{high}, set to {new[name]}")

    def move(name, value, why):
        print(f"! {name} {new[name]} -> {value}: {why}")
        new[name] = value

    if new["eff_over"] > 512:
        move("eff_over", 512, "a child must not be searched deeper than its parent")
    if (new["se_depth"] - 1) * new["se_share"] < 100:
        move("se_share", -(-100 // (new["se_depth"] - 1)), "the singular search needs a depth of 1")
        if new["se_share"] > known["se_share"][2]:
            sys.exit("se_depth is too small for any se_share in range")
    for kind in ("hist", "malus", "capt"):
        if new[f"{kind}_sub"] > new[f"{kind}_mult"]:
            move(f"{kind}_sub", new[f"{kind}_mult"], "a lesson at depth 1 must not teach the opposite")

    weight = sum(new[k] for k in ("corr_pawn", "corr_nonpawn", "corr_nonpawn", "corr_minor", "corr_moves", "corr_moves4"))
    if weight * new["corr_sum_rate"] > 81920:
        move("corr_sum_rate", 81920 // weight, "corrections would overshoot the error they answer")

    changed = {k: v for k, v in new.items() if v != known[k][0]}
    for k, v in changed.items():
        print(f"{k:<18}{known[k][0]:>8} -> {v}")
    print(f"{len(tuned)} read, {len(changed)} change")
    if "--write" in sys.argv:
        for k, v in changed.items():
            if several:
                source, n = re.subn(rf"(\n    {k} = [^;=]*?)(?: => -?\d+)?;", rf"\g<1> => {v};", source)
            else:
                source, n = re.subn(rf"(\n    {k} = )-?\d+,", rf"\g<1>{v},", source)
            assert n == 1, k
        PARAMS.write_text(source)
        print(f"wrote {PARAMS}")


main()
