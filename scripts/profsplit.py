#!/usr/bin/env python3
"""Where a threat build's bench time goes (macOS: samply, dsymutil, atos).

    MORUMORI_BUNDLE=nets/v-thr-lab100.nnue cargo build --profile profiling --target-dir target/thr
    scripts/profsplit.py target/thr/profiling/MoruMori-1 [bench depth, default 16]

Everything hot is inlined into `Accumulators::evaluate`, `Accumulators::push`
and the search, so a profile by symbol says little. This takes each sample's
address, asks atos for the chain of inlined functions there and files the
sample under the first rule below that matches a function of the chain,
innermost first. Time in library code (memcpy) is filed under the engine
function that called it. Loading the network is left out, as in bench's nps.
"""
import collections
import json
import os
import re
import subprocess
import sys
import tempfile

SYNC = "refresh and bucket change: piece part from the cache (sync), its rows included"
REFRESH = "refresh: threat enumeration and its rows"
PLAIN = "plain build: accumulator update, refresh and pairwise products"
RECORD = "change finding at push (threats::record)"
INDEX = "indexing (threats::index) and row lists (step)"
ROWS = "row add/sub (rows_into)"
PRODUCTS = "accumulator load/store and pairwise products"
OUTPUT = "output layers (layer1, layer2, output)"
EVAL = "evaluate: walk back, the rest"
PUSH = "push bookkeeping"
SEARCH = "search, move generation, hash table, the rest"
LOAD = "loading"

# (category, file, functions), tried on each frame from the innermost outwards.
RULES = [
    (RECORD, "threats.rs", {"record"}),
    (INDEX, "threats.rs", {"index"}),
    (ROWS, "nnue_sparse.rs", {"rows_into"}),
    (PRODUCTS, "nnue_sparse.rs", {"update_transform_tiled", "apply_tiled", "transform", "apply_rows", "update_transform_rows"}),
    (PLAIN, "nnue_sparse.rs", {"update_transform"}),
    (PLAIN, "nnue.rs", {"update", "update_transform", "refresh", "add_sub", "add_sub2", "add2_sub2"}),
    (OUTPUT, "nnue_sparse.rs", {"layer1", "layer2", "output", "dot"}),
    (INDEX, "nnue_threats.rs", {"step"}),
    (PUSH, "nnue_threats.rs", {"push_threats", "push_null_threats"}),
]
# A refresh takes everything inside it, whatever the innermost function is.
WHOLE = [(SYNC, "nnue_threats.rs", "sync"), (REFRESH, "nnue_threats.rs", "refresh")]
# By the function the code was inlined into, when no rule matched.
OUTER = {"sync": SYNC, "refresh": REFRESH, "evaluate": EVAL, "push": PUSH, "push_null": PUSH, "record": RECORD}
# Functions that only run while the network is loaded.
STARTUP = {"top_sums", "fill", "fill_rows", "parse", "install", "init", "main", "read_head", "init_tables"}

FRAME = re.compile(r"^(.*) \(in [^)]*\) \(([^:)]*):(\d+)\)$")


def last_piece(symbol):
    """A mangled symbol ends with the length of its last name, then the name."""
    for n in range(1, min(60, len(symbol))):
        if symbol[:-n].endswith(str(n)) and re.fullmatch(r"[A-Za-z_]\w*", symbol[-n:]):
            return symbol[-n:]
    return symbol


def classify(chain):
    parsed = []
    for line in chain:
        m = FRAME.match(line)
        name, file = (m.group(1), m.group(2)) if m else (line.split(" (in ")[0], "?")
        if name.startswith("_R"):
            name = last_piece(name)
        parsed.append((re.sub(r"<.*", "", name), file))
    for cat, rule_file, rule_name in WHOLE:
        if any(name == rule_name and file in (rule_file, "?") for name, file in parsed):
            return cat
    for name, file in parsed:
        for cat, rule_file, names in RULES:
            if file == rule_file and name in names:
                return cat
    outer = parsed[-1][0] if parsed else "?"
    if outer in STARTUP:
        return LOAD
    if outer in ("push", "push_null") and any(f == "threats.rs" for _, f in parsed):
        return RECORD
    return OUTER.get(outer, SEARCH)


def main():
    binary = sys.argv[1]
    depth = sys.argv[2] if len(sys.argv) > 2 else "16"
    tmp = tempfile.mkdtemp(prefix="profsplit")
    prof, dsym = os.path.join(tmp, "p.json"), os.path.join(tmp, "b.dSYM")
    subprocess.run(["dsymutil", binary, "-o", dsym], check=True, stderr=subprocess.DEVNULL)
    out = subprocess.run(["samply", "record", "--save-only", "-r", "4000", "-o", prof, "--", binary, "bench", depth],
                         check=True, capture_output=True, text=True).stdout
    print([l for l in out.splitlines() if l.endswith("nps")][-1])
    p = json.load(open(prof))
    libs = [l["name"] for l in p["libs"]]
    ours = os.path.basename(binary)
    # Per sample: the innermost address in our binary (the leaf, or the caller of library code).
    hits = collections.Counter()
    for t in p["threads"]:
        ft, st, fn, rt = t["frameTable"], t["stackTable"], t["funcTable"], t["resourceTable"]
        # Weighted by the processor time since the previous sample: a thread that waits counts nothing.
        for s, w in zip(t["samples"]["stack"], t["samples"]["threadCPUDelta"]):
            w = w or 0
            while s is not None:
                f = st["frame"][s]
                res = fn["resource"][ft["func"][f]]
                if res is not None and res >= 0 and libs[rt["lib"][res]] == ours:
                    break
                s = st["prefix"][s]
            hits[ft["address"][f] if s is not None else None] += w
    addrs = sorted(a for a in hits if a is not None)
    listing = os.path.join(tmp, "addrs")
    with open(listing, "w") as f:
        f.write("\n".join(hex(0x100000000 + a) for a in addrs) + "\n")
    dwarf = os.path.join(dsym, "Contents/Resources/DWARF", ours)
    text = subprocess.run(["atos", "-o", dwarf, "-i", "-l", "0x100000000", "-f", listing],
                          check=True, capture_output=True, text=True).stdout
    # One chain per address, each closed by an empty line (an unknown address gives an empty chain).
    chains = [c.splitlines() for c in text.split("\n\n")[:-1]] if not text.startswith("\n") else None
    if chains is None or len(chains) != len(addrs):
        chains, cur = [], []
        for line in text.split("\n")[:-1]:
            if line:
                cur.append(line)
            else:
                chains.append(cur)
                cur = []
    assert len(chains) == len(addrs), (len(chains), len(addrs))
    split = collections.Counter()
    for a, chain in zip(addrs, chains):
        split[classify(chain)] += hits[a]
    split[LOAD] += hits[None]
    total = sum(split.values())
    counted = total - split.pop(LOAD)
    print(f"{total / 1e6:.2f} s of processor time, {counted / 1e6:.2f} s of it in the search")
    for cat, w in split.most_common():
        print(f"{100 * w / counted:6.2f}%  {cat}")


if __name__ == "__main__":
    main()
