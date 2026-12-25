"""Look up MoruMori-1 in the official CCRL complete rating lists."""

from html.parser import HTMLParser
from http.client import HTTPException
import re
import ssl
import sys
from threading import Lock, Thread
from time import monotonic
from typing import Literal, TypedDict
from urllib.request import Request, urlopen

_FETCH_SECONDS = 5
_SOCKET_SECONDS = 3
_MAX_BYTES = 8 * 1024 * 1024
_FRESH_SECONDS = 60 * 60
_RETRY_SECONDS = 60

# CCRL adds hardware to the display name, and made "MoruMori 1.0.2.7" of
# "MoruMori-1 0.2.7". Of several versions the ranked or else the best one counts.
_ENGINE = re.compile(r"MoruMori(?:-1)?(?: [0-9]+(?:\.[0-9]+)*)?(?: (?:32|64)-bit)?(?: [1-9][0-9]*CPU)?")
_COMPUTED_ON = re.compile(r"Computed on ([A-Za-z]+ [0-9]{1,2}, [0-9]{4}) with\b")
# CCRL repeats tied places on each row, e.g. 4&#8209;5. Both engines rank fourth.
_RANK = re.compile(r"([1-9][0-9]*)(?:[-‑–][1-9][0-9]*)?")
_ELO = re.compile(r"[-−]?[0-9]+")


class _Ranking(TypedDict):
    name: str
    url: str
    status: Literal["unlisted", "ranked", "unavailable"]
    rank: int | None
    elo: int | None
    as_of: str | None
    rows: list[tuple[str, int, int | None]]


class _RatingTable(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.complete = False
        self.has_rows = False
        self.rows: list[tuple[str, int, int | None]] = []
        self.rank: int | None = None
        self.elo: int | None = None
        self._active = False
        self._has_header = False
        self._cells: list[str] = []
        self._text: list[str] | None = None

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        if tag == "table" and not self._active and not self.complete:
            self._active = "rating_table" in (dict(attrs).get("class") or "").split()
        elif self._active:
            if tag == "tr":
                self._cells.clear()
                self._text = None
            elif tag in ("td", "th") and len(self._cells) < 3:
                self._text = []

    def handle_data(self, data: str) -> None:
        if self._text is not None:
            self._text.append(data)

    def handle_endtag(self, tag: str) -> None:
        if not self._active:
            return
        if tag in ("td", "th") and self._text is not None:
            self._cells.append(" ".join("".join(self._text).split()))
            self._text = None
        elif tag == "tr" and len(self._cells) == 3:
            self._record_row(*self._cells)
        elif tag == "table":
            self._active = False
            self.complete = True

    def _record_row(self, rank_text: str, name: str, elo_text: str) -> None:
        if (rank_text, name, elo_text) == ("Rank", "Name", "Rating"):
            self._has_header = True
            return
        if not self._has_header:
            return

        match = _ENGINE.fullmatch(name)
        place = _RANK.fullmatch(rank_text)
        if not name or (rank_text and not place) or not _ELO.fullmatch(elo_text):
            if match:
                raise ValueError("Invalid CCRL rank or Elo for MoruMori")
            return
        self.has_rows = True
        rank = int(place[1]) if place else None
        elo = int(elo_text.replace("−", "-"))
        if not match:
            self.rows.append((name, elo, rank))
            return
        # A blank Rank is intentional: CCRL only ranks eligible best versions.
        if rank is not None:
            if self.rank is None or rank < self.rank:
                self.rank, self.elo = rank, elo
        elif self.rank is None and (self.elo is None or elo > self.elo):
            self.elo = elo


_Result = tuple[int | None, int | None, str | None, list[tuple[str, int, int | None]]]


def _parse(page: str) -> _Result:
    table = _RatingTable()
    table.feed(page)
    table.close()
    if not table.complete or not table.has_rows:
        raise ValueError("Incomplete or unrecognized CCRL rating list")
    date = _COMPUTED_ON.search(page)
    return table.rank, table.elo, date[1] if date else None, table.rows


def _fetch(url: str, deadline: float) -> _Result:
    # CCRL blocks urllib's default user agent. Identify the app, not the user.
    # The URL is fixed and engine matching is entirely local.
    request = Request(url, headers={"User-Agent": "ChessDashboard/1.0"})
    page = bytearray()
    context = ssl.create_default_context()
    if sys.platform == "darwin" and not context.get_ca_certs():
        context.load_verify_locations("/etc/ssl/cert.pem")
    with urlopen(request, timeout=_SOCKET_SECONDS, context=context) as response:
        while monotonic() < deadline:
            chunk = response.read1(min(64 * 1024, _MAX_BYTES + 1 - len(page)))
            if not chunk:
                break
            page.extend(chunk)
            if len(page) > _MAX_BYTES:
                raise ValueError("CCRL rating list exceeded download limit")
        else:
            raise TimeoutError("CCRL download exceeded time limit")
    return _parse(page.decode("utf-8"))


class _Source:
    def __init__(self, name: str, path: str) -> None:
        self.name = name
        self.url = f"https://computerchess.org.uk/{path}/rating_list_all.html"
        self._lock = Lock()
        self._worker: Thread | None = None
        self._deadline = 0.0
        self._refresh_after = 0.0
        self._last_good: _Result | None = None

    def refresh_if_due(self) -> tuple[Thread, float] | None:
        with self._lock:
            now = monotonic()
            if now < self._refresh_after:
                return None
            if self._worker is None:
                self._deadline = now + _FETCH_SECONDS
                # DNS and slow responses cannot hold up callers indefinitely.
                self._worker = Thread(target=self._refresh, args=(self._deadline,), daemon=True)
                self._worker.start()
            return self._worker, self._deadline

    def _refresh(self, deadline: float) -> None:
        result = None
        try:
            result = _fetch(self.url, deadline)
        except (OSError, HTTPException, ValueError):
            pass  # Keep the last published result, including a confirmed absence.
        finally:
            with self._lock:
                if result is not None:
                    self._last_good = result
                self._refresh_after = monotonic() + (_FRESH_SECONDS if result is not None else _RETRY_SECONDS)
                self._worker = None

    def ranking(self) -> _Ranking:
        with self._lock:
            result = self._last_good
        if result is None:
            return dict(name=self.name, url=self.url, status="unavailable", rank=None, elo=None, as_of=None, rows=[])
        rank, elo, as_of, rows = result
        return dict(name=self.name, url=self.url, status="ranked" if rank is not None else "unlisted",
                    rank=rank, elo=elo, as_of=as_of, rows=rows)


_SOURCES = (_Source("CCRL 40/15", "4040"), _Source("CCRL Blitz", "404"))


def rankings() -> list[_Ranking]:
    """Return official ranks, or the latest known result if a refresh fails."""
    refreshes = [source.refresh_if_due() for source in _SOURCES]
    for refresh in refreshes:
        if refresh is not None:
            worker, deadline = refresh
            worker.join(max(0.0, deadline - monotonic()))
    return [source.ranking() for source in _SOURCES]
