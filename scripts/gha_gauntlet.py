#!/usr/bin/env python3
"""Paired gauntlets on GitHub Actions (.github/workflows/gauntlet.yml).

  scripts/gha_gauntlet.py dispatch --name NAME --cand REF --cand-bench N \
      [--cand-net URL|FILE|-] [--ctrl v0.2.7] [--ctrl-bench 1094977] \
      [--ctrl-net -] [--set a|top|peers|quanticade|exact|frc] [--tc 60+0.6] [--overhead 100] [--threads 1] \
      [--books v1|both|frc] [--release] [--per-shard K] [--first N] [--games 18] [--shards 20]
  scripts/gha_gauntlet.py combine RUN_ID [RUN_ID ...]

Two of our builds, the candidate and a control, play the same openings
against the same outside engines on the same runner, on the real clock, so
that cand - ctrl is measured against engines rated near the top of CCRL.
Measurement only (CONTRIBUTING.md, project rules): the games stay in the run's
artifacts and never reach training, tuning or our test positions.

Each shard plays, for every opponent, one fastchess gauntlet in which the
opponent meets cand and ctrl in turn (`-tournament gauntlet -seeds 1`),
`games` games each, at most nproc - 1 at a time. fastchess gives every
pairing its own opening from the first `games / 2` lines of the shuffled
book; with that number odd, cand and ctrl each play every one of them once
with both colours. The book is v1 (`scripts/openings.sh` from the ctrl
build), shuffled by the run's seed, and each shard starts at its own offset.

Every engine keeps back time for the GUI on each move, as much as its authors
chose for the lists: 10 to 100 ms. That is little at 60+0.6 and the whole
increment at 10+0.1, so to compare two clocks give the shorter one the same
share of it: --tc 10+0.1 --overhead 16.7. (Viridithas has no such option.)

--threads gives every engine that many search threads; as many games run at
once as the runner has CPUs for beside one, at least one. The hash stays at
64 MB and the overheads as they are, for all alike. Before the first game each
engine has to show, by its processor time in a short search, that it uses
them (`cores`).

--ctrl - plays the candidate alone, in half the time. With the --seed of an
earlier run it plays that run's openings again: so one build at one and at
four threads.

For an exact rating of one build (`--ctrl -`; scripts/rank.py reads the games):

--release plays the file we published for the tag --cand instead of a build
of the runner's own: profile-guided and for AVX2, as the opponents are.

--books both plays half of the pairs from v1 and half from the level book v6,
in turns; frc plays Chess960 from its book. Every pairing of a run then has
openings of its own, and --first N leaves out those that an earlier run with
the same --seed has used.

--per-shard K gives each runner K of the set's opponents instead of all, with
K times shards a multiple of the set's places; an opponent that stands in the
set three times gets three times the games.

The opponents are the authors' official linux x86-64 release binaries
(the AVX2 / x86-64-v3 asset), or, where a release has none, a build at the
tag from the authors' source with their official network; each one's
bench node count is checked against the number in scripts/gauntlet.sh's
records before it plays. `fetch` and `check` run those steps in the
workflow; `engines` prints the set as the workflow's matrix.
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
import subprocess
import sys
import tempfile
import time

WORKFLOW = "gauntlet.yml"
NET_RELEASE = "nets-test"

# get URL SHA256 FILE: download and check.
GET = """get() { curl -fsSL --retry 3 -o "$3" "$1"; echo "$2  $3" | sha256sum -c - >/dev/null; }
"""

# lld and llvm-profdata of the clang in use, where they are not on the PATH.
LLVM = """PATH="$(dirname "$(readlink -f "$(command -v clang)")"):$PATH"
"""


def release(url, sha):
    return f'get {url} {sha} engine\nchmod +x engine\n'


def source(repo, tag, commit):
    return (f"git clone -q --depth 1 --branch {tag} https://github.com/{repo}.git src\n"
            f'test "$(git -C src rev-parse HEAD)" = {commit}\n')


# name: (blitz, 40/15, bench, how it comes, recipe). Ratings and benches as
# scripts/gauntlet.sh and EXPERIMENTS.md ("Second gauntlet set") record
# them, except RubiChess: `bench` prints the 5273886 of the authors' release
# commit ("Bench: 5273886"), not the 8774718 noted for our build, and
# the sets `peers` and `exact`, which are recorded here. The five of `top` have
# the ratings of the Blitz list of 2026-12-25 and the 40/15 list of 2026-12-24.
# None: that version is not on the list.
ENGINES = {
    "RubiChess-20240817": (3693, 3567, 5273886, "official release zip, linux x86-64-avx2 binary and its net", GET + """
get https://github.com/Matthies/RubiChess/releases/download/20240817/RubiChess-20240817.zip 03f613173cdd34998d8a01e972d8348791d11369c1506e96cc33467a1666bf86 r.zip
unzip -q r.zip
mv RubiChess-20240817/linux/RubiChess-20240817_x86-64-avx2 engine
mv RubiChess-20240817/nn-bc638d5ec9-20240730.nnue .
rm -rf r.zip RubiChess-20240817
chmod +x engine
"""),
    "Stockfish-12": (3657, 3542, 3624569, "built from official-stockfish/Stockfish sf_12 (no release binary on GitHub), profile-build x86-64-avx2, net nn-82215d0fd0df from tests.stockfishchess.org", GET + source("official-stockfish/Stockfish", "sf_12", "c306d838697011da0a960758dde3f7ede6849060") + """
get https://tests.stockfishchess.org/api/nn/nn-82215d0fd0df.nnue 82215d0fd0df3cde17fc47ac024c5b5736823ec390200abdd705c44660c69ee4 src/src/nn-82215d0fd0df.nnue
make -C src/src -j"$(nproc)" profile-build ARCH=x86-64-avx2 COMP=gcc >build.log 2>&1 || { tail -50 build.log; exit 1; }
mv src/src/stockfish engine
rm -rf src build.log
"""),
    "Seer-2.8.0": (3641, 3542, 4148985, "built from connormcmonigle/seer-nnue v2.8.0 (release has Windows binaries only), make pgo for x86-64-v3, net q0x35ddef41 from seer-training", GET + source("connormcmonigle/seer-nnue", "v2.8.0", "f9b341ea1ffc79fde5acf7e6f382c3a4e29a8e19") + """
get https://github.com/connormcmonigle/seer-training/releases/download/0x35ddef41/q0x35ddef41.bin f2a63c40d58bc74e630fc40be9385fb5789d129f30aa2b98b024a0f8f78ec185 src/build/eval.bin
sed -i 's/-march=native -mtune=native/-march=x86-64-v3/' src/build/makefile
make -C src/build pgo EVALFILE=eval.bin >build.log 2>&1 || { tail -50 build.log; exit 1; }
mv src/build/seer engine
rm -rf src build.log
"""),
    "Koivisto-9.0": (3632, 3522, 4380745, "official release binary Koivisto_9.0-linux-avx2-pgo", GET + release(
        "https://github.com/Luecx/Koivisto/releases/download/v9.0/Koivisto_9.0-linux-avx2-pgo",
        "1c28f937c0dae37e7f3834f8d0ce318d77da33bf2d392b23597c4b4b67e99b36")),
    "PlentyChess-8.0.0": (3773, 3616, 3939470, "official release binary PlentyChess-8.0.0-linux-avx2", GET + release(
        "https://github.com/Yoshie2000/PlentyChess/releases/download/b-v8.0.0/PlentyChess-8.0.0-linux-avx2",
        "bd3e811ee696cb602d716c48601b3298dd1944624d71ed6f1e1db86c0f0980ee")),
    "Reckless-0.9.0": (3770, 3620, 3652336, "official release binary reckless-linux-avx2", GET + release(
        "https://github.com/codedeliveryservice/Reckless/releases/download/v0.9.0/reckless-linux-avx2",
        "09ba1634faaffec55d237a7efecfb27d5152f6f1400f24dd63af9bde00a054f6")),
    "Viridithas-20.0.0": (3751, 3609, 3749873, "official release binary viridithas-20-linux-x86-64-v3", GET + release(
        "https://github.com/cosmobobak/viridithas/releases/download/v20.0.0/viridithas-20-linux-x86-64-v3",
        "eb53de2fde546f3ba294407e3e8986dc3859bb1818f2ef4cf2fd85d077779973")),
    "Obsidian-16.0": (3749, 3604, 3125283, "built from gab8192/Obsidian v16.0 (release has Windows binaries only), its PGO build=avx2, net net87perm from Obsidian-nets", GET + source("gab8192/Obsidian", "v16.0", "2838ce52c1a3f997cb1175b360cd8c6b2ae6791c") + """
get https://github.com/gab8192/Obsidian-nets/releases/download/nets/net87perm.bin 26cc34cc2f8df06d2c0c0cc0c2fade6cd354326c5c73e363fa6284d3e3362b16 src/net87perm.bin
make -C src build=avx2 EVALFILE=net87perm.bin >build.log 2>&1 || { tail -50 build.log; exit 1; }
mv src/Obsidian engine
rm -rf src build.log
"""),
    "Stormphrax-8.0.0": (3747, 3607, 5933306, "official release binary stormphrax-8.0.0-avx2-bmi2", GET + release(
        "https://github.com/Ciekce/Stormphrax/releases/download/v8.0.0/stormphrax-8.0.0-avx2-bmi2",
        "01aa7cfa6135a5ddd24ad80a85945b0b1c310d7f1f3fb41e3bea4951f38ef8f7")),
    # The engines of `peers`: Blitz list of 2026-12-25, 40/15 list of
    # 2026-12-24, one CPU. Margins on the Blitz list, with its games:
    # Quanticade 15 (1,048), pawnocchio 10 (3,754), Hobbes 12 (1,764),
    # Stormphrax 10 (3,328), Igel 15 (1,055), Incipit 12 (1,825), Berserk 9
    # (4,038), Halogen 8 (8,119). The benches are those of the authors' tagged
    # commits, but for Quanticade's, which depends on the compiler: clang gives
    # 9250715, as the authors' release binary (Windows, bmi2) does; gcc fuses
    # multiply-adds across statements and gives the 9776079 of the tagged commit.
    "Quanticade-Phoenix-4.0": (3761, 3605, 9250715, "built from Quanticade/Quanticade Phoenix-4.0 (release has Windows binaries only), its release build with clang x86-64-bmi2, net net64 from Quanticade/Networks", GET + source("Quanticade/Quanticade", "Phoenix-4.0", "2cb3f06fef57428730f67b65b3b71e0f7927c9de") + """
get https://github.com/Quanticade/Networks/raw/5dfd71301f92fc9f825bda8027fba84f1151a6c4/net64.nnue b725829cf57689b8bb2373714a35fb8c60e637f4035711f34477e5e647ff0c8d src/net64.nnue
make -C src -j"$(nproc)" CC=clang build=x86-64-bmi2 >build.log 2>&1 || { tail -50 build.log; exit 1; }
mv src/Quanticade engine
rm -rf src build.log
"""),
    "pawnocchio-2.0": (3759, None, 2626237, "official release binary pawnocchio-2.0-linux-x86_64_v3; the 40/15 list has 2.0.1 only", GET + release(
        "https://github.com/JonathanHallstrom/pawnocchio/releases/download/v2.0/pawnocchio-2.0-linux-x86_64_v3",
        "e0b85431d1078d749e03c45bdab46a25892b90bf4c14014c5259cca3ac633046")),
    "Hobbes-4.0": (3759, 3610, 1491378, "official release binary hobbes-linux-avx2", GET + release(
        "https://github.com/kelseyde/hobbes-chess-engine/releases/download/4.0/hobbes-linux-avx2",
        "d558de76f1487863d21528d84a1fed8fe4462b44da726bda90415cd46ee8cdde")),
    "Igel-3.9.0": (3748, 3602, 2247685, "built from vshcherbyna/igel 3.9.0 (release has Windows binaries only), its clang PGO build for x86-64-v3, net 820573bc from its release 0.8", GET + LLVM + source("vshcherbyna/igel", "3.9.0", "50147bd7fda666db8f8e474edeff8c07878f7153") + """
mkdir src/src/weights
get https://github.com/vshcherbyna/igel/releases/download/0.8/820573bc.universal 820573bc46b4614f79470de0f15432d1d5ca3e3e9078d3b2964654e02becdc59 src/src/weights/820573bc.universal
sed -i 's/-march=native/-march=x86-64-v3/' src/src/makefile
make -C src/src pgo CLANGCC=clang++ CLANGLD=lld PROFDATA=llvm-profdata >build.log 2>&1 || { tail -50 build.log; exit 1; }
mv src/src/igel engine
rm -rf src build.log
"""),
    "Incipit-0.6.0": (3743, None, 3358633, "official release binary incipit-v0.6.0-linux-x86-64 (held to its AVX2 code by INCIPIT_ISA in the workflow); not on the 40/15 list", GET + release(
        "https://github.com/adamtwiss/incipit/releases/download/v0.6.0/incipit-v0.6.0-linux-x86-64",
        "11be35e929ab09411cd19b096c55f621c18ed434c9412a77fae977972e3c0c74")),
    "Berserk-14": (3743, 3600, 2811728, "built from jhonnold/berserk 14 (release has Windows binaries only), its clang PGO build avx2-pext, net berserk-9b84c340af7e from berserk-networks", GET + LLVM + source("jhonnold/berserk", "14", "8ae895a6151695be4a50d4fb65b0c131659c513a") + """
get https://github.com/jhonnold/berserk-networks/releases/download/networks/berserk-9b84c340af7e.nn 9b84c340af7e45f6e07f0046235ccb327f4ae0840c8ee2c4b97b99121e5c5084 src/src/berserk-9b84c340af7e.nn
make -C src/src pgo ARCH=avx2-pext >build.log 2>&1 || { tail -50 build.log; exit 1; }
mv src/src/berserk engine
rm -rf src build.log
"""),
    "Halogen-16.0.0": (3723, 3592, 4323379, "official release binary Halogen-16.0.0-linux-x86_64-avx2-pext", GET + release(
        "https://github.com/KierenP/Halogen/releases/download/v16/Halogen-16.0.0-linux-x86_64-avx2-pext",
        "07e680ffc3a0e7c8f184dfb221e3c7da1a577f6cd3b08e5474be3c4896925e53")),
    # The top of the list, for `exact`: the same two lists, one CPU. Margins on
    # the Blitz list, with its games: Stockfish 9 (4,625), Triumviratus 12
    # (1,822), Gaia 20 (523), Coda 11 (2,406), Cinder 11 (2,828), Integral 10
    # (3,266), Alexandria 12 (1,817). All play AVX2 code (Gaia by GAIA_SIMD in
    # the workflow), but for Coda, which has AVX-512 kernels for the network
    # and no switch for them. The benches of Stockfish, Coda, Integral and
    # Alexandria are those of the tagged commits, Triumviratus's that of its
    # release notes; Gaia's is what the release binary prints, and Cinder has
    # none: the nodes of a search to depth 16 (PROBES).
    "Stockfish-19": (3793, 3628, 2497913, "built from official-stockfish/Stockfish sf_19 (its release binary picks AVX-512 by itself), profile-build x86-64-bmi2, net nn-1a298aa575a0 from tests.stockfishchess.org", GET + source("official-stockfish/Stockfish", "sf_19", "edb0d9db6731067ec50ce619ff372b463bc4dd5d") + """
get https://tests.stockfishchess.org/api/nn/nn-1a298aa575a0.nnue 1a298aa575a085434d29027978dc36867fe9c5bcea9376654b7a8eba1e52dfc2 src/src/nn-1a298aa575a0.nnue
make -C src/src -j"$(nproc)" profile-build ARCH=x86-64-bmi2 COMP=gcc >build.log 2>&1 || { tail -50 build.log; exit 1; }
mv src/src/stockfish engine
rm -rf src build.log
"""),
    "Triumviratus-8.0": (3787, 3629, 137419, "official release binary Triumviratus_8.0_linux_avx2", GET + release(
        "https://github.com/Tors3/Triumviratus/releases/download/v8.0/Triumviratus_8.0_linux_avx2",
        "ecf91f514f72865f077cb505fedb135c012b49ecb22db5720d51b3cc2ae7849e")),
    "Gaia-4.4.3": (3780, 3620, 7957510, "official release binary gaiachess-linux-universal (held to its AVX2 code by GAIA_SIMD in the workflow)", GET + release(
        "https://github.com/jromang/gaiachess/releases/download/v4.4.3/gaiachess-linux-universal",
        "8c0cec811a8f880e1ef763f42911c2bdf5d21b9a94378e35730dff1ae1615509")),
    "Coda-0.9.4": (3769, 3612, 2303278, "official release binary coda-0.9.4-linux-x86-64-v3", GET + release(
        "https://github.com/adamtwiss/coda/releases/download/v0.9.4/coda-0.9.4-linux-x86-64-v3",
        "5919dbf153abfa7cb9f728f242723f3e7c218c35bc04e1b53bd02fceb121e5b8")),
    "Cinder-0.6.1": (3763, 3607, 241664, "official release binary cinder-v0.6.1-linux-avx2", GET + release(
        "https://github.com/brunocodutra/cinder/releases/download/v0.6.1/cinder-v0.6.1-linux-avx2",
        "16b7c6ca425a64027d036e3109e9e3d2f93bfe1568e95b523fd3d1fd3e602869")),
    "Integral-8": (3755, 3610, 2276423, "built from aronpetko/integral v8 (release has Windows binaries only), its avx2_bmi2 build, net haxorus from integral-networks", GET + source("aronpetko/integral", "v8", "cc1321bfb553c2f7c1b70958b7e2f9464b49ab96") + """
get https://github.com/aronpetko/integral-networks/releases/download/haxorus/haxorus.nnue bf11ca1a4c8d27d86419a4c64d84a553d7a8023f5528de1788df35e8ecc067f2 src/haxorus.nnue
make -C src avx2_bmi2 >build.log 2>&1 || { tail -50 build.log; exit 1; }
mv src/integral engine
rm -rf src build.log
"""),
    "Alexandria-9.1.0": (3754, 3606, 7415803, "built from PGG106/Alexandria v9.1.0 (release has Windows binaries only), its x86-64-bmi2 build, net net10 from Alexandria-networks, whose hash the source names", GET + source("PGG106/Alexandria", "v9.1.0", "f49c4c2d081988ca36ac18378a42250f7601fcb0") + """
get https://github.com/PGG106/Alexandria-networks/releases/download/net10/nn.net c7a2b6ca795818ee563a9d5b99ce194fbbdfabbe601eaeefe03a4f5fb4571486 src/nn.net
make -C src build=x86-64-bmi2 EVALFILE=nn.net >build.log 2>&1 || { tail -50 build.log; exit 1; }
mv src/Alexandria engine
rm -rf src build.log
"""),
}
# Engines whose node count does not come from `engine bench`: what to tell
# them over UCI instead, and the word that begins the last line of the answer.
PROBES = {
    "Triumviratus-8.0": ("bench", "Nodes searched"),
    "Cinder-0.6.1": ("ucinewgame\nposition startpos\ngo depth 16", "bestmove"),
}
# What we published ourselves: tag: (file, SHA-256 of the zip, the engine in it).
RELEASES = {
    "v0.3.3": ("https://github.com/VSHT3/MoruMori-1-releases/releases/download/v0.3.3/MoruMori-1-0.3.3-linux-x64.zip",
               "0771db283d6110ced4822c20ddaea3bb9d774d3cd400e384e2830c0ba531982c", "MoruMori-1-0.3.3-linux-x64"),
}
SETS = {
    "a": ["RubiChess-20240817", "Stockfish-12", "Seer-2.8.0", "Koivisto-9.0"],
    "top": ["PlentyChess-8.0.0", "Reckless-0.9.0", "Viridithas-20.0.0", "Obsidian-16.0", "Stormphrax-8.0.0"],
    # About as strong as 0.3.x: a score near half says most about where we stand.
    "peers": ["Quanticade-Phoenix-4.0", "pawnocchio-2.0", "Hobbes-4.0", "Stormphrax-8.0.0",
              "Igel-3.9.0", "Incipit-0.6.0", "Berserk-14", "Halogen-16.0.0"],
    "quanticade": ["Quanticade-Phoenix-4.0"],
    # The top of the Blitz list with one CPU, and everybody near 0.3.3 on it.
    # Three of the twenty places are Quanticade's: Alexander asks how we stand
    # beside the first engine of Slovakia.
    "exact": ["Quanticade-Phoenix-4.0", "Stockfish-19", "Triumviratus-8.0", "Gaia-4.4.3", "PlentyChess-8.0.0",
              "Reckless-0.9.0", "Coda-0.9.4", "Quanticade-Phoenix-4.0", "Cinder-0.6.1", "Hobbes-4.0", "pawnocchio-2.0",
              "Integral-8", "Alexandria-9.1.0", "Viridithas-20.0.0", "Quanticade-Phoenix-4.0", "Obsidian-16.0",
              "Stormphrax-8.0.0", "Igel-3.9.0", "Berserk-14", "Incipit-0.6.0"],
    # Rated on the Chess960 list too (scripts/rank.py has those ratings).
    "frc": ["Reckless-0.9.0", "PlentyChess-8.0.0", "Stormphrax-8.0.0", "Viridithas-20.0.0"],
}
# What 0.2.7 measured against set a on the Blitz scale (scripts/gauntlet.sh),
# and its commit with its own network: no other control hangs from that number.
ANCHOR = {"a": 3654}
ANCHORED = ("2df8532a68b4e9e45ad184195a8d3a5f83a05b67", "-")


def cache_key(name):
    return f"{name}-{hashlib.sha256(ENGINES[name][4].encode()).hexdigest()[:16]}"


# Workflow side.

def names(which):
    """The engines of a set, each once."""
    return list(dict.fromkeys(SETS[which]))


def engines(a):
    print(json.dumps([{"name": n, "key": cache_key(n)} for n in names(a.set)]))


def share(a):
    """One shard's opponents with their games and first opening (from 1), as
    the workflow's shard reads them."""
    pairs = a.games // 2
    if not a.per_shard:  # everybody, and all from the same openings
        print(json.dumps([{"name": n, "games": a.games, "start": a.first + a.shard * pairs + 1} for n in names(a.set)]))
        return
    places = SETS[a.set]
    mine, start = {}, a.first + a.shard * a.per_shard * pairs + 1
    for i in range(a.shard * a.per_shard, (a.shard + 1) * a.per_shard):
        name = places[i % len(places)]
        mine[name] = mine.get(name, 0) + 1
    out = []
    for name, times in mine.items():
        out.append({"name": name, "games": times * a.games, "start": start})
        start += times * pairs
    print(json.dumps(out))


def both(a):
    """The two books in turns, line by line, each in an order the seed gives."""
    books = []
    for path in a.books:
        lines = [line for line in open(path).read().splitlines() if line]
        random.Random(f"{a.seed} {len(books)}").shuffle(lines)
        books.append(lines)
    sys.stdout.writelines(f"{line}\n" for pair in zip(*books) for line in pair)


def ours(a):
    """Our published engine of a tag as DIR/MoruMori-1."""
    url, sha, member = RELEASES[a.tag]
    os.makedirs(a.dir, exist_ok=True)
    subprocess.run(["bash", "-euo", "pipefail", "-c", GET + f"""get {url} {sha} ours.zip
unzip -q ours.zip {member}
mv {member} MoruMori-1
chmod +x MoruMori-1
rm ours.zip"""], cwd=a.dir, check=True)


def fetch(a):
    os.makedirs(a.dir, exist_ok=True)
    subprocess.run(["bash", "-euo", "pipefail", "-c", ENGINES[a.name][4]], cwd=a.dir, check=True)


def cores_used(path, threads, seconds=4):
    """How many processors a search of the start position keeps busy (Linux)."""
    path = os.path.abspath(path)
    p = subprocess.Popen([path], cwd=os.path.dirname(path), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         stderr=subprocess.DEVNULL, text=True, bufsize=1)

    def until(word):
        for line in p.stdout:
            if line.startswith(word):
                return
        sys.exit(f"{path}: ended before its {word}")

    def busy():
        # utime and stime of all threads, behind the name in brackets.
        fields = open(f"/proc/{p.pid}/stat").read().rsplit(")", 1)[1].split()
        return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")

    p.stdin.write("uci\n")
    until("uciok")
    p.stdin.write(f"setoption name Hash value 64\nsetoption name Threads value {threads}\nucinewgame\nisready\n")
    until("readyok")
    cpu, wall = busy(), time.monotonic()
    p.stdin.write(f"position startpos\ngo movetime {seconds * 1000}\n")
    until("bestmove")
    used = (busy() - cpu) / (time.monotonic() - wall)
    p.stdin.write("quit\n")
    p.wait(20)
    return used


def cores(a):
    """Fail unless the engine's search uses the threads it is given."""
    used = cores_used(a.engine, a.threads)
    print(f"{a.engine}: Threads {a.threads} keeps {used:.2f} processors busy")
    if not 0.7 * a.threads <= used <= 1.1 * a.threads:
        sys.exit(f"{a.engine}: Threads {a.threads} should keep {a.threads} busy")


def probe(directory, commands, last):
    """What an engine says to `commands`, up to the line that begins with `last`."""
    p = subprocess.Popen(["./engine"], cwd=directory, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         stderr=subprocess.DEVNULL, text=True, bufsize=1)
    p.stdin.write(f"uci\nisready\n{commands}\n")
    text = ""
    for line in p.stdout:
        text += line
        if line.startswith(last):
            break
    p.stdin.write("quit\n")
    p.wait(20)
    return text


def check(a):
    """Run the engine's bench in its directory; its node count must match.
    With several threads, see that it uses them."""
    blitz, long, bench, how, _ = ENGINES[a.name]
    if a.name in PROBES:
        text = probe(a.dir, *PROBES[a.name])
    else:
        out = subprocess.run(["./engine", "bench"], cwd=a.dir, stdin=subprocess.DEVNULL, capture_output=True,
                             text=True, timeout=600)
        text = out.stdout + out.stderr
    found = re.search(rf"\b{bench}\b", text) is not None
    digest = hashlib.sha256(open(os.path.join(a.dir, "engine"), "rb").read()).hexdigest()
    info = {"name": a.name, "bench": bench, "bench_ok": found, "how": how, "sha256": digest}
    if a.threads > 1:
        info["cores_used"] = round(cores_used(os.path.join(a.dir, "engine"), a.threads), 2)
    with open(os.path.join(a.dir, "engine.json"), "w") as f:
        json.dump(info, f, indent=1)
    print(json.dumps(info, indent=1))
    if not found:
        print(text[-3000:])
        sys.exit(f"{a.name}: bench {bench} not found in its output")
    if a.threads > 1 and info["cores_used"] < 0.7 * a.threads:
        sys.exit(f"{a.name}: Threads {a.threads} keeps only {info['cores_used']} processors busy")


def overhead(a):
    """The fastchess argument that sets an engine's time reserve to a share of its default."""
    if a.percent == 100:
        return
    path = os.path.abspath(a.engine)
    out = subprocess.run([path], input="uci\nquit\n", cwd=os.path.dirname(path), capture_output=True, text=True,
                         timeout=60).stdout
    m = re.search(r"option name (Move ?Overhead) type spin default (\d+) min (\d+)", out)
    if not m:
        # Viridithas 20 has no such option: whatever it keeps stays as it is.
        return
    print(f"option.{m[1]}={max(int(m[3]), round(int(m[2]) * a.percent / 100))}")


def summarize(a):
    """Per (build, opponent) results and terminations from the shard's PGNs."""
    stats = {}
    for pgn in sorted(glob.glob(os.path.join(a.dir, "*.pgn"))):
        for game in re.split(r"\n(?=\[Event )", open(pgn, encoding="utf-8", errors="replace").read()):
            tag = dict(re.findall(r'^\[(\w+) "([^"]*)"\]', game, re.M))
            white, black, result = tag.get("White"), tag.get("Black"), tag.get("Result")
            if result not in ("1-0", "0-1", "1/2-1/2"):
                continue
            build = white if white in ("cand", "ctrl") else black
            opp = black if build == white else white
            s = stats.setdefault(build, {}).setdefault(opp, {"w": 0, "l": 0, "d": 0, "time_losses": 0,
                                                              "opp_time_losses": 0, "terminations": {}, "openings": {}, "drawn": {}})
            fen = tag.get("FEN", "")
            points = 0.5 if result == "1/2-1/2" else float((result == "1-0") == (white == build))
            s["openings"][fen] = s["openings"].get(fen, 0) + points
            if result == "1/2-1/2":
                s["d"] += 1
                s["drawn"][fen] = s["drawn"].get(fen, 0) + 1
            elif (result == "1-0") == (white == build):
                s["w"] += 1
            else:
                s["l"] += 1
            term = tag.get("Termination", "")
            s["terminations"][term] = s["terminations"].get(term, 0) + 1
            if term == "time forfeit":
                loser = white if result == "0-1" else black
                s["time_losses" if loser == build else "opp_time_losses"] += 1
    out = json.load(open(a.meta))
    out["results"] = stats  # openings: points by opening; drawn: draws by opening
    out["engines"] = {}
    for path in sorted(glob.glob(os.path.join(a.engines, "*", "engine.json"))):
        info = json.load(open(path))
        out["engines"][info["name"]] = info
    with open(a.out, "w") as f:
        json.dump(out, f, indent=1)
    print(json.dumps(out, indent=1))


# Ratings: the Python block of scripts/gauntlet.sh, unchanged but for taking
# its rows as an argument and leaving an engine out of a list it is not on.

def expected(diff):
    return 1 / (1 + 10 ** (-diff / 400))


def estimate(rows, column):
    """The one rating under which the expected points equal the points made."""
    played = [(r[column], r[3], r[4], r[5]) for r in rows if r[column] and r[3] + r[4] + r[5]]
    points = sum(w + d / 2 for _, w, l, d in played)
    games = sum(w + l + d for _, w, l, d in played)
    if not games or points in (0, games):
        return None
    low, high = 0.0, 6000.0
    for _ in range(60):
        mid = (low + high) / 2
        if sum((w + l + d) * expected(mid - a) for a, w, l, d in played) < points:
            low = mid
        else:
            high = mid
    rating = (low + high) / 2
    # Margin: the spread of the points actually made, turned into rating by
    # how fast the expected points move with it.
    variance = slope = 0.0
    for a, w, l, d in played:
        n = w + l + d
        s = (w + d / 2) / n
        e = expected(rating - a)
        # Games that all went one way show no spread and still are luck: at most this much.
        variance += w * (1 - s) ** 2 + d * (0.5 - s) ** 2 + l * s ** 2 if 0 < s < 1 else n * e * (1 - e)
        slope += n * math.log(10) / 400 * e * (1 - e)
    return rating, 1.96 * math.sqrt(variance) / slope


def print_table(rows):
    print(f"  {'opponent':18s} {'score':>7s}  {'on the Blitz list':>19s}  {'on the 40/15 list':>19s}")
    for name, blitz, long, w, l, d in rows:
        n = w + l + d
        if not n:
            continue
        s = (w + d / 2) / n
        if 0 < s < 1:
            diff = -400 * math.log10(1 / s - 1)
            on_long = f"{long:5d} -> {long + diff:5.0f}" if long else "  not on it"
            print(f"  {name:18s} {100 * s:6.1f}%  {blitz:5d} -> {blitz + diff:5.0f}        {on_long}")
        else:
            print(f"  {name:18s} {100 * s:6.1f}%  (all one way: no estimate from this opponent)")
    for label, column in (("Blitz", 1), ("40/15", 2)):
        total = sum(sum(r[3:]) for r in rows if r[column])
        e = estimate(rows, column)
        if e:
            print(f"about {e[0]:.0f} +/- {e[1]:.0f} on the scale of the CCRL {label} list ({total} games, local estimate)")


# Student's t by degrees of freedom.
T95 = dict(enumerate((4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.160, 2.145, 2.131,
                      2.120, 2.110, 2.101, 2.093), 2))


def alone(row, column):
    """The rating by one opponent's games. Where all went one way that is no
    number; then the one at which this happens as often as not."""
    a, w, l, d = row[column], *row[3:]
    n = w + l + d
    if not a or not n:
        return None
    if w < n and l < n:
        return estimate([row], column)[0]
    return a + math.copysign(400 * math.log10(1 / (2 ** (1 / n) - 1)), w - l)


def spread(rows, column):
    """(margin, lowest, highest) of the rating by how far the opponents, each
    asked alone, disagree. The margin of `estimate` is the luck of the games;
    this one also holds that a build does better against some engines than
    against others, and that their own ratings are not exact."""
    each = [e for e in (alone(r, column) for r in rows) if e]
    df = len(each) - 1
    if df not in T95:
        return None
    mean = sum(each) / len(each)
    return T95[df] * math.sqrt(sum((x - mean) ** 2 for x in each) / df / len(each)), min(each), max(each)


def paired_margin(shards, listed, ratings):
    """Margin of cand - ctrl in Elo. Both met the same opponents on the same
    openings, so an opening, over all opponents, is one observation: how far
    its points beyond the expected ones move either rating. `listed` names the
    opponents that the two `ratings` come from, with their own on the list."""
    moved, openings = {}, []
    for build, sign in (("cand", 1), ("ctrl", -1)):
        beyond, slope = {}, 0.0
        for s in shards:
            for opp, rating in listed.items():
                e = expected(ratings[build] - rating)
                for fen, points in s["results"].get(build, {}).get(opp, {}).get("openings", {}).items():
                    beyond[fen] = beyond.get(fen, 0) + points - 2 * e
                    slope += 2 * math.log(10) / 400 * e * (1 - e)
        openings.append(beyond.keys())
        for fen, x in beyond.items():
            moved[fen] = moved.get(fen, 0) + sign * x / slope
    if len(openings[0] & openings[1]) < 30:  # a run from before the openings were kept
        return None
    mean = sum(moved.values()) / len(moved)
    return 1.96 * math.sqrt(sum((x - mean) ** 2 for x in moved.values()))


# Local side.

def dispatch(a):
    # Local side only: the shards check out this file alone.
    from gha_match import gh, pin, publish_net
    nets = {}
    for side in ("cand", "ctrl"):
        net = getattr(a, f"{side}_net")
        if net != "-" and not net.startswith("https://"):
            if not os.path.isfile(net):
                sys.exit(f"--{side}-net: {net} is neither -, an https URL nor a file")
            net = publish_net(net)
        nets[side] = net
    if a.ctrl == "-":
        if a.games % (4 if a.books == "both" else 2):
            sys.exit("--games must be even, and with two books a multiple of 4")
        if a.shards * a.per_shard % len(SETS[a.set]):
            sys.exit(f"--shards times --per-shard must be a multiple of the {len(SETS[a.set])} places of the set")
    elif a.games % 4 != 2:
        sys.exit("--games must be 2 more than a multiple of 4 (an odd number of openings per shard)")
    elif a.books != "v1" or a.release or a.per_shard:
        sys.exit("--books, --release and --per-shard are for one build alone (--ctrl -)")
    if a.release and a.cand not in RELEASES:
        sys.exit(f"--release: no published file is recorded for {a.cand}")
    fields = {
        "name": a.name, "cand_ref": pin(a.cand), "cand_net": nets["cand"], "cand_bench": a.cand_bench,
        "ctrl_ref": pin(a.ctrl) if a.ctrl != "-" else "-", "ctrl_net": nets["ctrl"], "ctrl_bench": a.ctrl_bench,
        "set": a.set, "tc": a.tc, "overhead": f"{a.overhead:g}", "games": a.games, "shards": a.shards, "seed": a.seed,
    }
    # Named only where they differ, as before.
    for key, value, usual in (("threads", a.threads, 1), ("books", a.books, "v1"), ("per_shard", a.per_shard, 0),
                              ("first", a.first, 0), ("release", a.cand if a.release else "-", "-")):
        if value != usual:
            fields[key] = value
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
            if created >= started and r["displayTitle"].startswith(f"gauntlet {a.name}:"):
                print(r["url"], file=sys.stderr)
                print(r["databaseId"])
                return
    sys.exit("dispatched, but the run did not show up; see `gh run list --workflow gauntlet.yml`")


def combine(a):
    if len(set(map(str, a.run_ids))) < len(a.run_ids):
        sys.exit("a run is named twice")
    shards = []
    for run in a.run_ids:
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run(["gh", "run", "download", str(run), "--pattern", "shard-*", "--dir", tmp], check=True)
            for path in sorted(glob.glob(os.path.join(tmp, "shard-*", "summary.json"))):
                shards.append(json.load(open(path)))
    if not shards:
        sys.exit("no shard summaries found")
    engines_info = {}
    for s in shards:
        engines_info.update(s["engines"])
    first = shards[0]
    sets = {s["set"] for s in shards}
    if len(sets) > 1:
        sys.exit(f"runs of different sets: {sorted(sets)}")
    if len({s.get("threads", 1) for s in shards}) > 1:
        sys.exit("runs with different numbers of threads are not added up")
    threads = first.get("threads", 1)
    builds = ["cand", "ctrl"] if first["ctrl"] else ["cand"]
    if len({s["ctrl"] is None for s in shards}) > 1:
        sys.exit("runs with and without a control are not added up")
    if len({(s["tc"], s.get("overhead", 100), s["cand"]["sha"], s["cand"]["net"], s.get("books", "v1"),
             s.get("release", "-"), s["ctrl"] and (s["ctrl"]["sha"], s["ctrl"]["net"])) for s in shards}) > 1:
        sys.exit("runs of different builds, networks, books, clocks or move overheads are not added up")
    expected_shards = sum({s["run_id"]: s["shards"] for s in shards}.values())
    books = {(s["run_id"], s["book_sha256"]) for s in shards}
    print(f"{first['name']}: cand {first['cand']['ref']} ({first['cand']['sha'][:10]}, net {first['cand']['net']}) " +
          (f"vs ctrl {first['ctrl']['ref']} ({first['ctrl']['sha'][:10]}, net {first['ctrl']['net']}), "
           if first["ctrl"] else "without a control, ") +
          f"set {first['set']}, real clock {first['tc']}, Hash 64, " +
          (f"{threads} threads each" if threads > 1 else "one thread") +
          (f", move overheads at {first['overhead']}% of each engine's own" if first.get("overhead", 100) != 100 else "")
          + (", our published file" if first.get("release", "-") != "-" else "")
          + (f", books {first['books']}" if first.get("books", "v1") != "v1" else ""))
    print(f"shards: {len(shards)} of {expected_shards}" +
          ("" if len(shards) == expected_shards else "  (some failed or missing)"))
    if len({run for run, _ in books}) != len(books):
        print("warning: shards of one run used different books")
    cpus = sorted({s["cpu"] for s in shards})
    print(f"CPUs: {'; '.join(cpus)}; {first['concurrency']} game{'s' if first['concurrency'] > 1 else ''} at a time; "
          f"opening seed {first['seed']}")
    for name in names(first["set"]):
        if name in engines_info:
            info = engines_info[name]
            print(f"  {name}: {info['how']}, bench {info['bench']} {'ok' if info['bench_ok'] else 'MISMATCH'}" +
                  (f", {info['cores_used']} processors busy" if "cores_used" in info else ""))
    ratings = {}
    for build in builds:
        rows = []
        tl = otl = 0
        for name in names(first["set"]):
            blitz, long = ENGINES[name][:2]
            w = l = d = 0
            for s in shards:
                r = s["results"].get(build, {}).get(name)
                if r:
                    w, l, d = w + r["w"], l + r["l"], d + r["d"]
                    tl, otl = tl + r["time_losses"], otl + r["opp_time_losses"]
            rows.append((name, blitz, long, w, l, d))
        print(f"\n{build} ({first[build]['ref']}): time losses {tl}, opponents' time losses {otl}")
        for name, _, _, w, l, d in rows:
            print(f"  against {name}: {w} wins, {l} losses, {d} draws")
        print()
        print_table(rows)
        apart = [(label, spread(rows, column)) for label, column in (("Blitz", 1), ("40/15", 2))]
        if all(s for _, s in apart):
            print("these margins are the luck of the games alone; by how far the opponents disagree: "
                  + ", ".join(f"{label} +/- {s[0]:.0f} ({s[1]:.0f} to {s[2]:.0f})" for label, s in apart)
                  + ("; all games one way count as the rating at which that happens as often as not"
                     if any(sum(r[3:]) and sum(r[3:]) in r[3:5] for r in rows) else ""))
        games = sum(sum(r[3:]) for r in rows)
        points = sum(r[3] + r[5] / 2 for r in rows)
        if games:
            print(f"score {100 * points / games:.1f}% of {games} games")
        ratings[build] = {label: estimate(rows, column) for label, column in (("Blitz", 1), ("40/15", 2))}
    if len(builds) == 1:
        return
    print()
    for label, column in (("Blitz", 0), ("40/15", 1)):
        c, k = ratings["cand"][label], ratings["ctrl"][label]
        if c and k:
            diff = c[0] - k[0]
            # Without the openings only each margin alone: 35 to 50% too wide.
            listed = {name: ENGINES[name][column] for name in SETS[first["set"]] if ENGINES[name][column]}
            margin = paired_margin(shards, listed, {"cand": c[0], "ctrl": k[0]})
            print(f"cand - ctrl on the {label} scale: {diff:+.0f} +/- "
                  + (f"{margin:.0f} (by opening)" if margin is not None else f"{math.hypot(c[1], k[1]):.0f} (unpaired margin)"))
            if label == "Blitz" and first["set"] in ANCHOR and (first["ctrl"]["sha"], first["ctrl"]["net"]) == ANCHORED:
                print(f"anchored: {ANCHOR[first['set']]} + ({diff:+.0f}) = {ANCHOR[first['set']] + diff:.0f} "
                      f"on the Blitz scale (0.2.7 measured {ANCHOR[first['set']]} against set a)")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)

    d = sub.add_parser("dispatch", help="start a gauntlet on Actions")
    d.add_argument("--name", required=True)
    d.add_argument("--cand", required=True, help="git ref of the candidate")
    d.add_argument("--cand-net", default="-", help="https URL, local .nnue file, or - for the bundled net")
    d.add_argument("--cand-bench", required=True, type=int)
    d.add_argument("--ctrl", default="v0.2.7", help="git ref of the control, or - for none")
    d.add_argument("--ctrl-net", default="-")
    d.add_argument("--ctrl-bench", default=1094977, type=int)
    d.add_argument("--set", default="top", choices=sorted(SETS))
    d.add_argument("--tc", default="60+0.6")
    d.add_argument("--overhead", default=100, type=float, help="percent of its default Move Overhead each engine gets")
    d.add_argument("--threads", default=1, type=int, help="search threads of every engine")
    d.add_argument("--games", default=18, type=int, help="games per (build, opponent) per shard, 2 mod 4")
    d.add_argument("--shards", default=20, type=int)
    d.add_argument("--books", default="v1", choices=["v1", "both", "frc"], help="both: v1 and the level v6 in turns")
    d.add_argument("--release", action="store_true", help="play our published file of the tag --cand")
    d.add_argument("--per-shard", default=0, type=int, help="opponents per shard (default: all)")
    d.add_argument("--first", default=0, type=int, help="openings of the shuffled book to leave out")
    d.add_argument("--seed", default="", help="opening shuffle seed (default: the run id)")
    d.add_argument("--ref", default="", help="branch holding the workflow to run (default: the default branch)")
    d.set_defaults(func=dispatch)

    c = sub.add_parser("combine", help="add up the shards of one or more runs")
    c.add_argument("run_ids", nargs="+")
    c.set_defaults(func=combine)

    e = sub.add_parser("engines", help="(workflow) the set's engines as a matrix")
    e.add_argument("--set", required=True, choices=sorted(SETS))
    e.set_defaults(func=engines)

    e = sub.add_parser("share", help="(workflow) one shard's opponents")
    e.add_argument("--set", required=True, choices=sorted(SETS))
    e.add_argument("--shard", required=True, type=int)
    e.add_argument("--per-shard", required=True, type=int)
    e.add_argument("--games", required=True, type=int)
    e.add_argument("--first", required=True, type=int)
    e.set_defaults(func=share)

    e = sub.add_parser("both", help="(workflow) two books in turns, shuffled by the seed")
    e.add_argument("seed")
    e.add_argument("books", nargs=2)
    e.set_defaults(func=both)

    e = sub.add_parser("ours", help="(workflow) download one of our published engines into DIR")
    e.add_argument("tag", choices=sorted(RELEASES))
    e.add_argument("dir")
    e.set_defaults(func=ours)

    f = sub.add_parser("fetch", help="(workflow) download or build one engine into DIR")
    f.add_argument("name", choices=sorted(ENGINES))
    f.add_argument("dir")
    f.set_defaults(func=fetch)

    k = sub.add_parser("check", help="(workflow) check one engine's bench")
    k.add_argument("name", choices=sorted(ENGINES))
    k.add_argument("dir")
    k.add_argument("--threads", default=1, type=int)
    k.set_defaults(func=check)

    b = sub.add_parser("cores", help="(workflow) check that an engine uses its threads")
    b.add_argument("engine")
    b.add_argument("threads", type=int)
    b.set_defaults(func=cores)

    o = sub.add_parser("overhead", help="(workflow) the fastchess option for a share of an engine's Move Overhead")
    o.add_argument("engine")
    o.add_argument("percent", type=float)
    o.set_defaults(func=overhead)

    z = sub.add_parser("summarize", help="(workflow) one shard's summary.json")
    z.add_argument("--dir", required=True, help="directory with the shard's PGNs")
    z.add_argument("--engines", required=True, help="directory of the opponents' directories")
    z.add_argument("--meta", required=True, help="JSON with the shard's settings")
    z.add_argument("--out", required=True)
    z.set_defaults(func=summarize)

    a = p.parse_args()
    if a.cmd in ("dispatch", "combine"):
        # gh finds the repository from the checkout this script is in.
        os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
    a.func(a)


if __name__ == "__main__":
    main()
