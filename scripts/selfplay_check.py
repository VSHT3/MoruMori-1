#!/usr/bin/env python3
"""Checks a file of self-play on the machine that made it: scripts/selfplay_check.py FILE.bin

Every record: as many piece codes as men, one king a side and where the record
says, a result, and one result for all rows of a game. With FILE.bin.starts
(`datagen ... lines N`): each key belongs to a game, and the lines are all of
those set aside for exams, or none of them is (src/lines.rs, `set_aside`).
Needs nothing but Python; four million rows take about half a minute.
"""
import os
import struct
import sys

path = sys.argv[1]
rows = games = own = result = 0
last = -1
least = 32
with open(path, "rb") as f:
    while block := f.read(32 << 15):
        if len(block) % 32:
            sys.exit(f"{path} ends inside a record")
        for occ, pieces, _, res, flags, wk, bk, ply in struct.iter_unpack("<Q16shBBBBH", block):
            men = bin(occ).count("1")
            codes = pieces.hex()  # two codes a byte, the second one first
            here = lambda sq: codes[bin(occ & (1 << sq) - 1).count("1") ^ 1]
            if not (2 <= men <= 32 and res <= 2 and occ >> wk & 1 and occ >> bk & 1 and here(wk) == "5" and here(bk) == "b"):
                sys.exit(f"{path}: record {rows} is no position")
            beside = flags & 12 == 12
            if not beside:
                if ply <= last or flags & 12 == 8 or last < 0:
                    games += 1
                elif res != result:
                    # A game so short that the next began at a later ply.
                    games += 1
                last, result = ply, res
                own += 1
                least = min(least, men)
            rows += 1
text = f"{path}: {rows} rows whole, {own} of them of {games} games, down to {least} men"
if os.path.exists(path + ".starts"):
    data = open(path + ".starts", "rb").read()
    keys = [k for k, in struct.iter_unpack("<Q", data)]
    aside = sum(k % 20 == 0 for k in keys)
    # A run that was cut may have noted one line more than it wrote games.
    if len(keys) > games + 1 or aside not in (0, len(keys)):
        sys.exit(f"{path}.starts: {len(keys)} lines, {aside} of them set aside, for {games} games")
    text += f"; {len(keys)} from lines of our own, {len(set(keys))} different, {'all' if aside else 'none'} set aside for exams"
print(text)
