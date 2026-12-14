"""Summarize local engine matches, with one run per PGN file."""

import math
import re
from collections import Counter
from datetime import date, datetime, timezone
from pathlib import Path
from threading import Lock

_MATCH_DIR = Path(__file__).resolve().parents[1] / "data" / "matches"
_RUN_NAME = re.compile(r"(\d{8}T\d{6}Z)-\d+-(?:stockfish|sprt|spsa|baseline)")
_TAG = re.compile(rb'\s*\[(\w+)\s+"((?:[^"\\]|\\.)*)"\s*\]\s*')
_COMPARISON = re.compile(r"\b(sprt|spsa)\b", re.IGNORECASE)
_STOCKFISH = re.compile(r"^\s*(?:stockfish\b|sf(?:\s*\d{4}\b|\b))", re.IGNORECASE)
_LEVEL = re.compile(r"^\s*(?:stockfish|sf)[\s_(-]*(?:elo[\s:=_-]*)?(\d{4})[ )_-]*$", re.IGNORECASE)
_CHECKOUT = re.compile(r"\bcheckout=([0-9a-f]{7,40})\b", re.IGNORECASE)
_COMMIT = re.compile(r"[0-9a-f]{7,40}", re.IGNORECASE)
_REQUIRED = {"White", "Black", "Result"}
_SCORES = {"1-0": 2, "1/2-1/2": 1, "0-1": 0}
_CACHE = {}
_LOCK = Lock()


def _comparison_side(names, kind):
    roles = (r"new|candidate", r"base|baseline") if kind == "SPRT" else (r"plus", r"minus")
    for i, name in enumerate(names):
        if re.search(rf"\b(?:{roles[0]})\b", name, re.IGNORECASE) and re.search(
            rf"\b(?:{roles[1]})\b", names[1 - i], re.IGNORECASE
        ):
            return i
    return None


def _matchup(tags, filename):
    names = (tags["White"], tags["Black"])
    if set(names) == {"MoruMori-1", "MoruMori-base"}:
        return "Baseline", names.index("MoruMori-1"), None
    comparison = _COMPARISON.search(tags.get("Event", "")) or _COMPARISON.search(filename)
    if comparison:
        kind = comparison[1].upper()
        return kind, _comparison_side(names, kind), None

    stockfish = []
    for i, color in enumerate(("White", "Black")):
        name, uci_name = names[i], tags.get(f"Engine{color}Name", "")
        level = _LEVEL.fullmatch(name) or _LEVEL.fullmatch(uci_name)
        if level or _STOCKFISH.match(name) or _STOCKFISH.match(uci_name):
            stockfish.append((i, int(level[1]) if level else None))
    if len(stockfish) == 1:
        opponent, rating = stockfish[0]
        return "Stockfish", 1 - opponent, rating

    for kind in ("SPRT", "SPSA"):
        side = _comparison_side(names, kind)
        if side is not None:
            return kind, side, None
    return None, None, None


def _estimate(ratings, games, points):
    if sum(ratings.values()) != games or not 0 < points < games:
        return None

    # Find the Elo whose expected total score matches the observed score.
    # Each opponent level contributes in proportion to the games played at it.
    offset = 400 * math.log10(points / (games - points))
    low, high = min(ratings) + offset, max(ratings) + offset
    while high - low > 0.0001:
        mid = (low + high) / 2
        expected = sum(n / (1 + 10 ** ((rating - mid) / 400)) for rating, n in ratings.items())
        if expected < points:
            low = mid
        else:
            high = mid
    return round((low + high) / 2)


def _game_start(tags):
    for key in ("UTCDate", "Date"):
        try:
            day = date.fromisoformat(tags.get(key, "").replace(".", "-")).isoformat()
        except ValueError:
            continue
        time = tags.get("UTCTime") if key == "UTCDate" else tags.get("Time")
        if not time and tags.get("GameStartTime", "").startswith(day):
            time = tags["GameStartTime"][11:19]
        return day, time or "00:00:00"
    return None


class _Run:
    def __init__(self, path):
        self.filename = path.stem
        generated = _RUN_NAME.fullmatch(self.filename)
        self.started = None
        if generated:
            try:
                started = datetime.strptime(generated[1], "%Y%m%dT%H%M%SZ")
            except ValueError:
                pass
            else:
                self.started = started.date().isoformat(), started.time().isoformat()
        self.stamp = None
        self.offset = 0
        self.tags = {}
        self.kind = None
        self.game_start = None
        self.name = None
        self.version = None
        self.commit = None
        self.controls = set()
        self.ratings = Counter()
        self.results = [0, 0, 0]  # losses, draws, wins
        self.history = []
        self.base = None
        self.row = None

    def _finish_game(self):
        tags = self.tags
        self.tags = {}
        score = _SCORES.get(tags.get("Result"))
        if score is None or not tags.get("White") or not tags.get("Black"):
            return
        kind, side, rating = _matchup(tags, self.filename)
        if side is None or (self.kind is not None and self.kind != kind):
            return
        self.kind = kind
        self.results[score if side == 0 else 2 - score] += 1
        if rating is not None:
            self.ratings[rating] += 1
        if kind == "Baseline":
            base = re.search(r"\bbase=([0-9a-f]+)", tags.get("Event", ""))
            self.base = base[1] if base else None
            games = sum(self.results)
            if games % 2 == 0:
                delta = _estimate({0: games}, games, self.results[2] + self.results[1] / 2)
                if delta is not None:
                    self.history.append((games, delta))

        color, other = ("White", "Black") if side == 0 else ("Black", "White")
        if self.started is None:
            start = _game_start(tags)
            if start is not None and (self.game_start is None or start < self.game_start):
                self.game_start = start
        if not self.version:
            self.version = tags.get("Version") or tags.get(f"Engine{color}Name")
        if self.name is None:
            self.name = "MoruMori-1" if self.started else tags[color]
        if self.commit is None:
            checkout = _CHECKOUT.search(tags.get("Event", ""))
            commit = tags.get("Commit", "")
            if _COMMIT.fullmatch(commit):
                self.commit = commit[:10]
            elif checkout:
                self.commit = checkout[1][:10]
        tc = tags.get("TimeControl") or tags.get(f"{color}TimeControl")
        nodes = re.search(r"\bnodes=(\d+)\b", tags.get("Event", ""))
        if nodes:
            tc = f"{int(nodes[1]):,} nodes"
        other_tc = tags.get(f"{other}TimeControl")
        if tc and tc not in {"?", "-"}:
            self.controls.add(f"{tc} vs {other_tc}" if other_tc not in (None, tc) else tc)

    def read(self, stream, stamp):
        stream.seek(self.offset)
        while line := stream.readline():
            # A running exporter can be between writes. Resume at the incomplete line.
            if self.started and not line.endswith(b"\n"):
                self.offset = stream.tell() - len(line)
                break
            line = line.removeprefix(b"\xef\xbb\xbf")
            if line.lstrip().startswith(b"[") and (match := _TAG.fullmatch(line)):
                key = match[1].decode()
                if key == "Event" or key in _REQUIRED and key in self.tags:
                    self._finish_game()
                self.tags[key] = re.sub(rb'\\(["\\])', rb'\1', match[2]).decode("utf-8", errors="replace")
            elif _REQUIRED <= self.tags.keys():
                self._finish_game()
        else:
            self.offset = stream.tell()
        if not self.started:
            self._finish_game()
        self.stamp = stamp

        losses, draws, wins = self.results
        games = losses + draws + wins
        if not games:
            return
        self.sort_key = self.started or self.game_start or (
            datetime.fromtimestamp(stamp[3] / 1e9, timezone.utc).date().isoformat(), "00:00:00"
        )
        tc = next(iter(self.controls), None) if len(self.controls) <= 1 else "mixed"
        version = self.version or self.name
        if self.commit:
            version = f"{version} (checkout {self.commit})"
        self.row = {
            "date": self.sort_key[0], "time": self.sort_key[1], "version": version, "tc": tc, "games": games,
            "history": self.history, "base": self.base,
            "delta": _estimate({0: games}, games, wins + draws / 2)
            if self.kind in ("Baseline", "SPRT") and len(self.controls) <= 1 else None,
            "wins": wins, "draws": draws, "losses": losses, "kind": self.kind,
            "elo": _estimate(self.ratings, games, wins + draws / 2)
            if self.kind == "Stockfish" and len(self.controls) <= 1 else None,
        }


def matches(directory=None):
    """Return oldest-first match summaries; unknown or unbounded ratings are null."""
    directory = Path(directory) if directory is not None else _MATCH_DIR
    with _LOCK:
        paths = {path for path in directory.glob("*") if path.suffix.lower() == ".pgn"}
        for path in list(_CACHE):
            if path.parent == directory and path not in paths:
                del _CACHE[path]
        runs = []
        for path in paths:
            try:
                stat = path.stat()
                stamp = (stat.st_dev, stat.st_ino, stat.st_size, stat.st_mtime_ns, stat.st_ctime_ns)
                run = _CACHE.get(path)
                if run is None or run.stamp != stamp:
                    if (run is None or not run.started or stamp[:2] != run.stamp[:2]
                            or stamp[2] <= run.stamp[2]):
                        run = _Run(path)
                    with path.open("rb") as stream:
                        run.read(stream, stamp)
                    _CACHE[path] = run
                if run.row is not None:
                    runs.append(run)
            except OSError:
                # A file may disappear while an exporter or user is rotating the logs.
                continue
        runs.sort(key=lambda run: (*run.sort_key, run.filename))
        return [run.row.copy() for run in runs]
