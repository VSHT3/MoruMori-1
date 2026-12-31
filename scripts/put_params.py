#!/usr/bin/env python3
"""Put tuned constants into src/params.rs by name.

  scripts/gha_spsa.py combine RUN_ID > a.txt
  scripts/put_params.py a.txt            check, and show what would change
  scripts/put_params.py a.txt --write    and write it

Reads the rounded assignments at the end of `gha_spsa.py combine`, or any
text holding `name=value`. Names the branch no longer has and values outside
its ranges are reported. A set of correction weights that would overshoot
is refused, not fixed by changing a rate that may have been held constant.
"""

import re
import sys
from pathlib import Path

PARAMS = Path(__file__).resolve().parents[1] / "src" / "params.rs"
DEFINITION = re.compile(r"\n    (\w+) = (-?\d+), (-?\d+), (-?\d+)")


def read(text):
    # The mean column has only one decimal. The assignments below it are
    # rounded from the full mean; the rest stayed at their starting values.
    table, marker, tail = text.partition(" constants change when rounded:")
    values = {k: int(v) for k, v in re.findall(r"\b([a-z]\w*)=(-?\d+)\b", tail if marker else text)}
    if marker:
        starts = re.findall(r"^(\w+)\s+(-?\d+)\s+-?\d+\.\d+\s+[+-]\d+\.\d+\s", table, re.M)
        if len(values) != int(table.splitlines()[-1].split()[0]):
            sys.exit("incomplete list of rounded constants")
        return {k: int(v) for k, v in starts} | values
    return values


def check_corrections(values):
    weights = ("corr_pawn", "corr_nonpawn", "corr_nonpawn", "corr_minor", "corr_moves", "corr_moves4")
    if "corr_sum_rate" in values and all(k in values for k in weights):
        weight = sum(values[k] for k in weights)
        rate = values["corr_sum_rate"]
        if weight * rate > 81920:
            sys.exit(f"corrections would overshoot: {weight} * {rate} > 81920 (corr_sum_rate at most {81920 // weight})")


def main():
    args = [a for a in sys.argv[1:] if a != "--write"]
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

    if "eff_over" in new and new["eff_over"] > 512:
        move("eff_over", 512, "a child must not be searched deeper than its parent")
    if "se_depth" in new and "se_share" in new and (new["se_depth"] - 1) * new["se_share"] < 100:
        move("se_share", -(-100 // (new["se_depth"] - 1)), "the singular search needs a depth of 1")
        if new["se_share"] > known["se_share"][2]:
            sys.exit("se_depth is too small for any se_share in range")
    for kind in ("hist", "malus", "capt"):
        if f"{kind}_sub" in new and f"{kind}_mult" in new and new[f"{kind}_sub"] > new[f"{kind}_mult"]:
            move(f"{kind}_sub", new[f"{kind}_mult"], "a lesson at depth 1 must not teach the opposite")

    check_corrections(new)

    changed = {k: v for k, v in new.items() if v != known[k][0]}
    for k, v in changed.items():
        print(f"{k:<18}{known[k][0]:>8} -> {v}")
    print(f"{len(tuned)} read, {len(changed)} change")
    if "--write" in sys.argv:
        for k, v in changed.items():
            source, n = re.subn(rf"(\n    {k} = )-?\d+,", rf"\g<1>{v},", source)
            assert n == 1, k
        PARAMS.write_text(source)
        print(f"wrote {PARAMS}")


if __name__ == "__main__":
    main()
