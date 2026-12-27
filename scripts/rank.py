#!/usr/bin/env python3
"""Where a build stands on the public rating lists, from gauntlets on Actions.

  scripts/rank.py lists                      # download the complete lists
  scripts/rank.py RUN_ID [RUN_ID ...]        # the reading (gha_gauntlet.py --ctrl -)
      [--list blitz|40/15|cegt|frc] [--book v1|v6] [--slow RUN_ID ...]

Measurement only (CONTRIBUTING.md): lists and games stay in data/strength/,
outside git, and reach neither training nor tuning nor openings.

**The fit.** Against opponent i we measure a distance d_i in Elo, with the
error of its games counted by pairs of games on one opening. The list gives
that opponent a rating r_i with a margin of its own. And an engine does better
against some opponents than against others, whatever the ratings say. So

    d_i / k + (rating on the list) = R + style_i + (error of the list) + (error of the games)

with R our rating, the errors as published and as counted, and the spread of
the styles estimated from the same games (half-normal prior, 10 Elo). k is how
much longer a distance looks in our games than on the list, whose games are
longer and more often drawn (prior: 1, give or take a factor of 1.4). R has a
flat prior. The 95% range of R holds all of it. 40,000 draws from the
posterior, each with the ratings of all other engines drawn too, give the
place and the chance of being ahead of each of them: an engine we played is
drawn with what our games say about it, any other from its margin alone.

**The place** counts every engine once: on the page as the list shows it, by
its best version on any number of processors; and among one-processor
entries, by its best version there. An engine whose authors only change
another one has no number on CCRL's page and is not counted there.
"""
import argparse
import html
import json
import math
import os
import re
import subprocess
import sys
import tempfile

import numpy as np

from gha_gauntlet import names

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
DATA = os.path.join(ROOT, "data", "strength")
URLS = {
    "blitz": "https://computerchess.org.uk/ccrl/404/rating_list_all.html",
    "40/15": "https://computerchess.org.uk/ccrl/4040/rating_list_all.html",
    "frc": "https://computerchess.org.uk/ccrl/404FRC/rating_list_all.html",
    "cegt": "http://www.cegt.net/40_40%20Rating%20List/40_40%20All%20Versions/rangliste.html",
}
TITLES = {"blitz": "CCRL Blitz", "40/15": "CCRL 40/15", "frc": "CCRL Chess960", "cegt": "CEGT 40/20"}
# Our name: the entry with one processor on each list. An engine that a list
# does not have in this very version is left out there.
ENTRIES = {
    "Stockfish-19": {"blitz": "Stockfish 19 64-bit", "cegt": "Stockfish 19.0 x64 1CPU", "frc": "Stockfish 19"},
    "Triumviratus-8.0": {"blitz": "Triumviratus 8.0 64-bit", "frc": "Triumviratus 8.0"},
    "Gaia-4.4.3": {"blitz": "Gaia 4.4.3 64-bit", "cegt": "Gaia 4.4.3 x64 1CPU", "frc": "Gaia 4.4.3"},
    "PlentyChess-8.0.0": {"blitz": "PlentyChess 8.0.0 64-bit", "cegt": "PlentyChess 8.0.0 x64 1CPU",
                          "frc": "PlentyChess 8.0.0"},
    "Reckless-0.9.0": {"blitz": "Reckless 0.9.0 64-bit", "cegt": "Reckless 0.9.0 x64 1CPU", "frc": "Reckless 0.9.0"},
    "Coda-0.9.4": {"blitz": "Coda 0.9.4 64-bit"},
    "Cinder-0.6.1": {"blitz": "Cinder 0.6.1 64-bit", "cegt": "Cinder 0.6.1 x64 1CPU"},
    "Quanticade-Phoenix-4.0": {"blitz": "Quanticade Phoenix 4.0 64-bit"},
    "Hobbes-4.0": {"blitz": "Hobbes 4.0 64-bit", "cegt": "Hobbes 4.0 x64 1CPU"},
    "pawnocchio-2.0": {"blitz": "pawnocchio 2.0 64-bit"},
    "Integral-8": {"blitz": "Integral 8 64-bit", "40/15": "Integral v8 64-bit", "cegt": "Integral v8 x64 1CPU"},
    "Alexandria-9.1.0": {"blitz": "Alexandria 9.1.0 64-bit", "cegt": "Alexandria 9.1 x64 1CPU"},
    "Viridithas-20.0.0": {"blitz": "Viridithas 20.0.0 64-bit", "cegt": "Viridithas 20.0.0 x64 1CPU",
                          "frc": "Viridithas 20.0.0"},
    "Obsidian-16.0": {"blitz": "Obsidian 16.0 64-bit", "cegt": "Obsidian 16.0 x64 1CPU"},
    "Stormphrax-8.0.0": {"blitz": "Stormphrax 8.0.0 64-bit", "cegt": "Stormphrax 8.0.0 x64 1CPU",
                         "frc": "Stormphrax 8.0.0"},
    "Igel-3.9.0": {"blitz": "Igel 3.9.0 64-bit", "cegt": "Igel 3.9.0 x64 1CPU"},
    "Berserk-14": {"blitz": "Berserk 14 64-bit", "cegt": "Berserk 14.0 x64 1CPU"},
    "Incipit-0.6.0": {"blitz": "Incipit 0.6.0 64-bit"},
}
DRAWS = 40_000
STYLE = 10.0  # Elo, scale of the prior of the styles' spread
STRETCH = math.log(1.4)  # scale of the prior of log k


# The lists.

def path_of(which):
    return os.path.join(DATA, "lists", which.replace("/", "-") + ".html")


def lists(_):
    os.makedirs(os.path.join(DATA, "lists"), exist_ok=True)
    for which, url in URLS.items():
        subprocess.run(["curl", "-fsSL", "--compressed", "-A", "Mozilla/5.0", "-o", path_of(which), url], check=True)
        rows, date = read_list(which)
        print(f"{TITLES[which]}: {len(rows)} entries, {date}")


def read_list(which):
    """[{name, rating, sd, rank, cores, family}] and the list's date."""
    text = open(path_of(which), encoding="latin-1" if which == "cegt" else "utf-8", errors="replace").read()
    rows = []
    for tr in re.findall(r'<tr class="(?:odd|even)">(.*?)</tr>', text, re.S):
        cells = [html.unescape(re.sub(r"<[^>]+>", "", c)).replace("\u2212", "-").strip()
                 for c in re.findall(r"<td[^>]*>(.*?)</td>", tr, re.S)]
        try:
            rank, name, rating, margin = cells[0], cells[1], int(cells[2]), int(cells[3])
        except (IndexError, ValueError):
            continue
        cores = re.search(r"(\d+)CPU", name)
        words = name.lower().split()
        family = "dragon" if "dragon" in name.lower() else words[0]
        rows.append({"name": name, "rating": rating, "sd": margin / 1.96, "rank": rank.strip("\xa0 "),
                     "cores": int(cores[1]) if cores else 1, "family": family})
    date = re.search(r"Computed on (\w+ \d+, \d+)", text)
    return rows, date[1] if date else "undated"


def best_of_each(rows, one_core, which):
    """The best entry of each engine. CCRL gives a number to one entry of an
    engine only, and none to an engine derived from another."""
    if which != "cegt":
        if not one_core:
            return [r for r in rows if r["rank"]]
        numbered = {r["family"] for r in rows if r["rank"]}
        rows = [r for r in rows if r["family"] in numbered]
    best = {}
    for r in rows:
        if (r["cores"] == 1 or not one_core) and r["rating"] > best.get(r["family"], {"rating": 0})["rating"]:
            best[r["family"]] = r
    return sorted(best.values(), key=lambda r: -r["rating"])


# The games.

def shards(run):
    """The shard summaries of a run, downloaded once it has ended."""
    kept = os.path.join(DATA, "exact-rank", f"{run}.json")
    if os.path.exists(kept):
        return json.load(open(kept))
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(["gh", "run", "download", str(run), "--pattern", "shard-*", "--dir", tmp], check=True)
        out = []
        for d in sorted(os.listdir(tmp)):
            path = os.path.join(tmp, d, "summary.json")
            if os.path.exists(path):
                out.append(json.load(open(path)))
    if not out:
        sys.exit(f"{run}: no shard has finished")
    if len(out) == out[0]["shards"]:
        os.makedirs(os.path.dirname(kept), exist_ok=True)
        json.dump(out, open(kept, "w"))
    else:
        print(f"{run}: {len(out)} of {out[0]['shards']} shards so far")
    return out


def level_book():
    """The positions of the level book, as a PGN's FEN tag begins."""
    path = os.path.join(ROOT, "books", "MoruMori-v6.epd")
    return {" ".join(line.split()[:4]) for line in open(path)} if os.path.exists(path) else set()


# How a game ends that both engines played by the rules, in fastchess's words, and
# the share of others (an illegal move, a disconnect, a stall) that an opponent may have.
PLAYED = ("", "normal", "adjudication", "time forfeit")
BROKEN_LIMIT = 0.02


def games(runs, book=None):
    """{opponent: [(points, draws) of each pair of games]}, time losses. An
    opponent with too many broken games is left out: they say nothing about strength."""
    level, pairs, late, seen, played, ends = level_book(), {}, [0, 0], set(), set(), {}
    for run in runs:
        for s in shards(run):
            played.add((s["cand"]["sha"], s["cand"]["net"], s.get("release", "-"), s["tc"], s.get("threads", 1)))
            for opp, r in s["results"]["cand"].items():
                # Two runs may share a seed (--first parts them), never an
                # opening: the same games twice would look like more games.
                again = {(opp, fen) for fen in r["openings"]} & seen
                if again:
                    sys.exit(f"{run}: {len(again)} openings against {opp} were already played in these runs")
                seen.update((opp, fen) for fen in r["openings"])
                if r["w"] + r["l"] + r["d"] != 2 * len(r["openings"]):
                    sys.exit(f"{run}, shard {s['shard']}, {opp}: not two games on every opening")
                for how, n in r["terminations"].items():
                    ends.setdefault(opp, [0, 0])[how in PLAYED] += n
                late[0] += r["time_losses"]
                late[1] += r["opp_time_losses"]
                for fen, points in r["openings"].items():
                    of = "v6" if " ".join(fen.split()[:4]) in level else "v1"
                    if book in (None, of):
                        # A run from before the draws were kept counts them by opponent only.
                        drawn = r["drawn"].get(fen, 0) if "drawn" in r else 2 * r["d"] / (r["w"] + r["l"] + r["d"])
                        pairs.setdefault(opp, []).append((points, drawn))
    if len(played) > 1:
        sys.exit("runs of different builds, clocks or threads are not read together")
    for opp, (broken, whole) in ends.items():
        out = broken > BROKEN_LIMIT * (broken + whole)
        if out:
            pairs.pop(opp, None)
        if broken and book is None:
            print(f"!!! {broken} of {broken + whole} games against {opp} ended by an illegal move, a disconnect or a stall: "
                  + ("LEFT OUT, read its PGNs first" if out else "they count as lost by whoever broke them"))
    return pairs, late


def distance(pairs):
    """Our distance to an opponent in Elo, its error, score, draws, games."""
    x = np.array([p for p, _ in pairs]) / 2
    n, score = len(x), x.mean()
    if n < 2 or score in (0, 1) or not x.std():
        sys.exit("an opponent with one result only: no distance and no error can be read from it")
    slope = 400 / math.log(10) / (score * (1 - score))
    return (-400 * math.log10(1 / score - 1), slope * x.std(ddof=1) / math.sqrt(n), score,
            sum(d for _, d in pairs) / (2 * n), 2 * n)


# The fit.

def fit(d, d_sd, r, r_sd, rng):
    """Draws of our rating, of the opponents' ratings, of the styles' spread
    and of the stretch k."""
    styles, logs = np.linspace(0, 40, 161), np.linspace(-1, 1, 81)
    style, stretch = (x.ravel() for x in np.meshgrid(styles, np.exp(logs)))
    y = d / stretch[:, None] + r
    w = 1 / ((d_sd / stretch[:, None]) ** 2 + r_sd ** 2 + style[:, None] ** 2)
    mean = (w * y).sum(1) / w.sum(1)
    log = (-0.5 * ((y - mean[:, None]) ** 2 * w - np.log(w)).sum(1) - 0.5 * np.log(w.sum(1))
           - len(d) * np.log(stretch) - 0.5 * (style / STYLE) ** 2 - 0.5 * (np.log(stretch) / STRETCH) ** 2)
    p = np.exp(log - log.max())
    at = rng.choice(len(p), DRAWS, p=p / p.sum())
    ours = rng.normal(mean[at], 1 / np.sqrt(w.sum(1)[at]))
    # What our games say of an opponent, beside what its list says.
    k = stretch[at][:, None]
    seen_var = (d_sd / k) ** 2 + style[at][:, None] ** 2
    seen = ours[:, None] - d / k
    weight = r_sd ** 2 / (r_sd ** 2 + seen_var)
    theirs = rng.normal(r + weight * (seen - r), np.sqrt(weight * seen_var))
    return ours, theirs, style[at], stretch[at]


def interval(x):
    low, high = np.percentile(x, [2.5, 97.5])
    return f"{np.mean(x):.0f} ({low:.0f} to {high:.0f})"


def reading(pairs, which, rng, full=True):
    rows, date = read_list(which)
    by_name = {r["name"]: r for r in rows}
    played = [o for o in names("exact") if o in pairs and entry(o, which) in by_name]
    left_out = [o for o in pairs if o not in played]
    if left_out and full:
        print(f"\nnot on the list in this version, left out with all their games: {', '.join(left_out)}")
    if len(played) < 2:
        print(f"{TITLES[which]}: fewer than two of the opponents are on it")
        return None
    r = np.array([by_name[entry(o, which)]["rating"] for o in played], float)
    r_sd = np.array([by_name[entry(o, which)]["sd"] for o in played])
    d, d_sd, score, drawn, n = map(np.array, zip(*(distance(pairs[o]) for o in played)))
    ours, theirs, style, stretch = fit(d, d_sd, r, r_sd, rng)
    if not full:
        print(f"  {TITLES[which]:14s} {interval(ours)}, {n.sum()} games, score {100 * (score * n).sum() / n.sum():.1f}%, "
              f"draws {100 * (drawn * n).sum() / n.sum():.1f}%")
        return ours
    print(f"\n{TITLES[which]}, list of {date}")
    print(f"  {'opponent':24s} {'list':>10s} {'games':>6s} {'score':>6s} {'draws':>6s}   alone it says")
    for i in np.argsort(-r):
        alone = 1.96 * math.hypot(d_sd[i], r_sd[i])
        print(f"  {played[i]:24s} {r[i]:5.0f} +/-{1.96 * r_sd[i]:2.0f} {n[i]:6d} {100 * score[i]:5.1f}% "
              f"{100 * drawn[i]:5.1f}%   {r[i] + d[i]:4.0f} +/- {alone:.0f}")
    print(f"  all: {n.sum()} games, score {100 * (score * n).sum() / n.sum():.1f}%, "
          f"draws {100 * (drawn * n).sum() / n.sum():.1f}%")
    print(f"  rating {interval(ours)}; styles spread by {np.median(style):.0f} Elo; "
          f"distances look {np.median(stretch):.2f} times as long as on the list "
          f"({np.percentile(stretch, 2.5):.2f} to {np.percentile(stretch, 97.5):.2f})")
    for one_core in ((True,) if which == "frc" else (False, True)):
        others = best_of_each(rows, one_core, which)
        if which == "cegt" and not one_core:
            continue
        draws = np.empty((DRAWS, len(others)))
        for j, o in enumerate(others):
            i = next((i for i, p in enumerate(played) if entry(p, which) == o["name"]), None)
            draws[:, j] = theirs[:, i] if i is not None else rng.normal(o["rating"], o["sd"], DRAWS)
        places = 1 + (draws > ours[:, None]).sum(1)
        low, high = np.percentile(places, [2.5, 97.5])
        values, counts = np.unique(places, return_counts=True)
        by_number = 1 + sum(o["rating"] > np.mean(ours) for o in others)
        print(f"  place {'with one processor' if one_core else 'on the page'}: most likely {values[counts.argmax()]}, "
              f"middle {np.median(places):.0f}, 95% {low:.0f} to {high:.0f}; {by_number} by the numbers as printed")
        if one_core and which == "blitz":
            continue
        for j, o in enumerate(others[:30]):
            chance = (ours > draws[:, j]).mean()
            if 0.01 < chance < 0.99 or j < 3:
                mark = "played" if any(entry(p, which) == o["name"] for p in played) else ""
                print(f"    ahead of {o['name']:36s} {o['rating']} : {100 * chance:3.0f}%  {mark}")
    return ours


def entry(opponent, which):
    e = ENTRIES[opponent]
    return e.get(which, e["blitz"] if which == "40/15" else None)


def main():
    if sys.argv[1:] == ["lists"]:
        return lists(None)
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("runs", nargs="+")
    p.add_argument("--list", default="blitz", choices=sorted(URLS))
    p.add_argument("--slow", nargs="+", default=[], help="runs at a slower clock, to be set beside the same opponents")
    a = p.parse_args()
    os.chdir(ROOT)
    rng = np.random.default_rng(1)
    pairs, late = games(a.runs)
    print(f"time losses: ours {late[0]}, theirs {late[1]}")
    reading(pairs, a.list, rng)
    print("\nBy book:")
    for book in ("v1", "v6"):
        part, _ = games(a.runs, book)
        if part:
            print(f" {book}")
            reading(part, a.list, rng, full=False)
    if a.slow:
        slow, late = games(a.slow)
        print(f"\nSlow clock (time losses: ours {late[0]}, theirs {late[1]}) beside the same opponents at the fast one:")
        gaps = []
        for o in slow:
            s, f = distance(slow[o]), distance(pairs[o])
            gaps.append((s[0] - f[0], s[1] ** 2 + f[1] ** 2))
            print(f"  {o:24s} {s[4]:4d} games {100 * s[2]:.1f}%, draws {100 * s[3]:.1f}%; "
                  f"fast {100 * f[2]:.1f}%, draws {100 * f[3]:.1f}%")
        gap = np.mean([g for g, _ in gaps])
        print(f"  slow less fast: {gap:+.0f} +/- {1.96 * math.sqrt(sum(v for _, v in gaps)) / len(gaps):.0f} Elo")
        reading(slow, a.list, rng, full=False)


if __name__ == "__main__":
    main()
