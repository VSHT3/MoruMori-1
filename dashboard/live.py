"""MoruMori-1's games on the CCRL broadcast, https://ccrl.live, for the Live view.

Requests go out only while the page asks (Live.snapshot): one every LIVE seconds for the running
games, each table once in TABLES seconds, and each finished game once, kept in the system's
temporary folder."""

import gzip
import hashlib
import html
import json
import re
import ssl
import sys
import tempfile
import time
from calendar import timegm
from http.client import HTTPException
from pathlib import Path
from threading import Lock, Thread
from urllib.error import HTTPError
from urllib.parse import quote, unquote
from urllib.request import Request, urlopen

BASE = 'https://ccrl.live'
CACHE = Path(tempfile.gettempdir()) / 'morumori-live'
EVENTS = ('The_Scavenging', 'MoruMori_and_Zangdar_Gauntlet')  # looked up even when we are not playing
LIVE, TABLES, AWAY, OFF_AIR = 5, 60, 30, 600  # seconds between requests
UNSEEN = 10  # stop this long after the page last asked
START = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1'
FILES = 'abcdefgh'
SAN = re.compile(r'([KQRBN]?)([a-h]?)([1-8]?)x?([a-h][1-8])(?:=?([QRBN]))?')
LISTED = re.compile(r'<a href="/pgns/[^"/]+/([^"/]+\.pgn)"[^>]*>.*?class="date">([^<]*)<', re.S)
VERDICT = re.compile(r'(?:\((.*?)\)\s*)?(-?\d+(?:\.\d+)?)/(\d+)\s+(\d+)')


def ours(name):
    return 'morumori' in name.lower()


def trust():
    context = ssl.create_default_context()
    if sys.platform == 'darwin' and not context.get_ca_certs():
        context.load_verify_locations('/etc/ssl/cert.pem')
    return context


def fetch(path):
    """The body, or None where the site has no such page. Raises OSError when it is away."""
    request = Request(BASE + path, headers={'User-Agent': 'MoruMori-1 stats page', 'Accept-Encoding': 'gzip'})
    try:
        with urlopen(request, timeout=10, context=trust()) as answer:
            body = answer.read()
            if answer.headers.get('Content-Encoding') == 'gzip':
                body = gzip.decompress(body)
    except HTTPError as error:
        if error.code == 404:
            return None
        raise
    except (HTTPException, EOFError) as error:
        raise OSError(str(error)) from error
    return body.decode('utf-8', 'replace')


class Position:
    """Just enough chess to follow a game score: squares are (file, rank), both from 0."""

    def __init__(self, fen):
        rows, turn, self.castling, self.ep, half, full = fen.split()
        self.white, self.half, self.full = turn == 'w', int(half), int(full)
        self.board = {}
        for i, row in enumerate(rows.split('/')):
            f = 0
            for c in row:
                if c.isdigit():
                    f += int(c)
                else:
                    self.board[f, 7 - i] = c
                    f += 1

    def fen(self):
        rows = (''.join(self.board.get((f, r), '1') for f in range(8)) for r in range(7, -1, -1))
        rows = '/'.join(re.sub('1+', lambda ones: str(len(ones[0])), row) for row in rows)
        return f"{rows} {'w' if self.white else 'b'} {self.castling or '-'} {self.ep} {self.half} {self.full}"

    def reaches(self, a, b):
        """Whether the piece on a could go to b, or attack it, leaving its king aside."""
        piece, (f, r), (tf, tr) = self.board[a], a, b
        df, dr, kind = tf - f, tr - r, piece.upper()
        if kind == 'P':
            up = 1 if piece == 'P' else -1
            if df:
                return abs(df) == 1 and dr == up
            return b not in self.board and (dr == up or dr == 2 * up and r == (1 if up == 1 else 6)
                                            and (f, r + up) not in self.board)
        if kind == 'N':
            return {abs(df), abs(dr)} == {1, 2}
        if kind == 'K':
            return max(abs(df), abs(dr)) == 1
        straight = not df or not dr
        if not (straight and kind in 'RQ' or abs(df) == abs(dr) and kind in 'BQ'):
            return False
        sf, sr = (df > 0) - (df < 0), (dr > 0) - (dr < 0)
        return all((f + sf * i, r + sr * i) not in self.board for i in range(1, max(abs(df), abs(dr))))

    def move(self, san):
        """Plays a move in game-score notation and returns it as from-to squares."""
        back = 0 if self.white else 7
        san = san.rstrip('+#!?')
        if san in ('O-O', 'O-O-O'):
            return self.push((4, back), (6 if san == 'O-O' else 2, back), None)
        match = SAN.fullmatch(san)
        if not match:
            raise ValueError(san)
        kind, file, rank, target, promotion = match.groups()
        target = FILES.index(target[0]), int(target[1]) - 1
        piece = (kind or 'P') if self.white else (kind or 'P').lower()
        for a in [a for a, c in self.board.items() if c == piece]:
            if file and FILES[a[0]] != file or rank and a[1] != int(rank) - 1 or not self.reaches(a, target):
                continue
            if not kind and not file and a[0] != target[0]:
                continue
            before = dict(self.board)
            self.place(a, target, promotion)
            king = next(s for s, c in self.board.items() if c == ('K' if self.white else 'k'))
            pinned = any(c.isupper() != self.white and self.reaches(s, king) for s, c in self.board.items())
            self.board = before
            if not pinned:
                return self.push(a, target, promotion)
        raise ValueError(san)

    def place(self, a, b, promotion):
        piece = self.board.pop(a)
        if piece in 'Pp' and a[0] != b[0] and b not in self.board:
            del self.board[b[0], a[1]]  # en passant
        if piece in 'Kk' and abs(a[0] - b[0]) == 2:
            self.board[(a[0] + b[0]) // 2, a[1]] = self.board.pop((7 if b[0] == 6 else 0, a[1]))
        if promotion:
            piece = promotion if self.white else promotion.lower()
        self.board[b] = piece

    def push(self, a, b, promotion):
        pawn = self.board[a] in 'Pp'
        self.half = 0 if pawn or b in self.board else self.half + 1
        self.place(a, b, promotion)
        self.ep = f'{FILES[a[0]]}{(a[1] + b[1]) // 2 + 1}' if pawn and abs(a[1] - b[1]) == 2 else '-'
        for square, rights in (((4, 0), 'KQ'), ((4, 7), 'kq'), ((0, 0), 'Q'), ((7, 0), 'K'), ((0, 7), 'q'), ((7, 7), 'k')):
            if square in (a, b):
                self.castling = ''.join(c for c in self.castling if c not in rights)
        self.full += not self.white
        self.white = not self.white
        return f'{FILES[a[0]]}{a[1] + 1}{FILES[b[0]]}{b[1] + 1}{(promotion or "").lower()}'


def replay(text):
    """A game score with every position, and what each engine thought of its own move."""
    tags = dict(re.findall(r'^\[(\w+) "(.*?)"\]', text, re.M))
    position = Position(tags.get('FEN', START))
    fens, moves, san, info = [position.fen()], [], [], []
    body = re.sub(r'^\[.*\]\s*$', '', text, flags=re.M)
    result = tags.get('Result', '*')
    for comment, token in re.findall(r'\{([^}]*)\}|([^\s{}]+)', body):
        if comment:
            verdict = VERDICT.fullmatch(' '.join(comment.split()))
            if verdict and info:
                line, score, depth, seconds = verdict.groups()
                info[-1] = dict(score=['cp', round(float(score) * 100)], depth=int(depth),
                                time=int(seconds), line=line or '')
            continue
        token = re.sub(r'^\d+\.+', '', token)
        if token in ('1-0', '0-1', '1/2-1/2'):
            result = token
        elif token and token != '*':
            try:
                moves.append(position.move(token))
            except (ValueError, KeyError):
                break  # the score is cut off here
            san.append(token)
            fens.append(position.fen())
            info.append(None)
    return dict(white=tags.get('White', ''), black=tags.get('Black', ''), site=tags.get('Site', ''),
                result=result, fens=fens, moves=moves, san=san, info=info)


def step(before, after):
    """The from and to squares between two positions one move apart, or None."""
    a, b = Position(before), Position(after)
    own = [s for s in a.board if a.board[s].isupper() == a.white]
    gone = [s for s in own if b.board.get(s) != a.board[s]]
    come = [s for s, c in b.board.items() if c.isupper() == a.white and a.board.get(s) != c]
    if len(gone) == 2:  # castling: show the king
        gone = [s for s in gone if a.board[s] in 'Kk']
        come = [s for s in come if b.board[s] in 'Kk']
    if len(gone) != 1 or len(come) != 1:
        return None
    return ''.join(f'{FILES[f]}{r + 1}' for f, r in (gone[0], come[0]))


class Event:
    """One tournament: the site's own table if it has one, and our finished games."""

    def __init__(self, slug):
        self.slug, self.site = slug, slug.replace('_', ' ')
        self.on = False
        self.due = dict.fromkeys(('list', 'table'), 0.0)
        self.table, self.files = None, None

    # The site also has /archives/<event>/games with every result, but its links go by number and
    # often lead to another game, so results come from the game scores themselves.

    def refresh(self, job):
        path = f'/pgns/{quote(self.slug)}/' if job == 'list' else f'/archives/{quote(self.slug)}/results'
        self.due[job] = time.monotonic() + (TABLES if self.on else OFF_AIR)
        body = fetch(path)
        if body is None:
            return
        if job == 'list':
            files = {}
            for name, date in LISTED.findall(body):
                name = unquote(html.unescape(name))
                if ours(name):
                    files[name] = timegm(time.strptime(date, '%m/%d/%Y %I:%M:%S %p'))
            self.files = files
        else:
            self.table = [dict(rank=r['rank'], name=r['name'], games=r['games'], points=r['points'], ours=ours(r['name']))
                          for r in json.loads(body)['standings']]


class Live:
    def __init__(self):
        self.lock = Lock()  # guards the state the page reads; never held during a request
        self.loading = Lock()  # one download of a finished game at a time
        self.thread, self.asked = None, 0.0
        self.next_live = self.next_table = 0.0
        self.checked = self.away = None  # Unix seconds of the last answer, and of the first failure since
        self.running = {}
        slugs = dict.fromkeys(EVENTS)
        if CACHE.is_dir():
            slugs.update(dict.fromkeys(p.name for p in CACHE.iterdir() if p.is_dir()))
        self.events = {slug: Event(slug) for slug in slugs}
        self.scores = {}  # finished games by (event, file, date)

    def snapshot(self):
        with self.lock:
            self.asked = time.monotonic()
            if not self.thread:
                self.thread = Thread(target=self.run, daemon=True)
                self.thread.start()
            games = [{k: v for k, v in g.items() if k not in ('pgn_at', 'tried')} for g in self.running.values()]
            events = [self.report(e) for e in self.events.values() if e.files]
            listed = all(e.due['list'] for e in self.events.values())  # each list was asked for at least once
        events.sort(key=lambda e: (e['on'], e['games'][0]['time']), reverse=True)
        return dict(checked=bool(self.checked), away=self.away, retry=AWAY, running=games, events=events, listed=listed)

    def report(self, event):
        games = []
        for name, date in event.files.items():
            score = self.scores.get((event.slug, name, date))
            if score:
                white, black, result = score['white'], score['black'], score['result']
            else:
                white, _, black = re.sub(r'^\d+_|\.pgn$', '', name).replace('_', ' ').partition(' vs ')
                result = None
            games.append(dict(id=f'{event.slug}/{name}', white=white, black=black, result=result, time=date))
        games.sort(key=lambda g: g['time'], reverse=True)
        page = 'archive' if event.table else 'pgns'
        return dict(site=event.site, url=f'{BASE}/{page}/{quote(event.slug)}', on=event.on,
                    table=event.table, games=games)

    def run(self):
        while True:
            with self.lock:
                if time.monotonic() - self.asked > UNSEEN:
                    self.thread = None
                    return
            now = time.monotonic()
            try:
                if now >= self.next_live:
                    self.next_live = now + LIVE
                    self.follow()
                elif not self.away and now >= self.next_table:
                    self.tables(now)
            except Exception as error:  # an answer we cannot read must not end the view
                print('ccrl.live:', repr(error), flush=True)
            time.sleep(.25)

    def follow(self):
        """One request for the running games: a score that is behind the board, else the list."""
        try:
            for game in self.running.values():
                stuck = time.monotonic() - game['pgn_at'] > TABLES and not game['result']
                if not game['tried'] and (game['count'] > len(game['moves']) or stuck):
                    game['tried'] = True
                    game['pgn_at'] = time.monotonic()
                    board = '' if game['board'] == 1 else f"/boards/{game['board']}"
                    self.score(game, fetch(f"/broadcasts/{game['port']}{board}/pgn"))
                    break
            else:
                self.broadcasts(json.loads(fetch('/broadcasts') or 'null'))
        except (OSError, ValueError, KeyError, TypeError) as error:
            if not self.away:
                print('ccrl.live is away:', repr(error), flush=True)
            self.away = self.away or time.time()
            self.next_live = time.monotonic() + AWAY
            return
        self.checked, self.away = time.time(), None

    def score(self, game, text):
        if text is None:
            return
        score = replay(text)
        if (score['white'], score['black']) != (game['white'], game['black']):
            return  # the next game has begun; the list will say so
        with self.lock:
            game.update({k: score[k] for k in ('fens', 'moves', 'san', 'info')},
                        result=None if score['result'] == '*' else score['result'])

    def broadcasts(self, items):
        running, on = {}, set()
        for item in items:
            slug = item['site'].replace(' ', '_')
            on.add(slug)
            if not ours(item['white'] + item['black']):
                continue
            key = item['port'], item['board']
            game = self.running.get(key)
            if not game or (game['white'], game['black']) != (item['white'], item['black']) \
                    or item['moveCount'] < game['count']:
                game = dict(id=f"{item['port']}/{item['board']}/{time.time():.0f}", port=item['port'],
                            board=item['board'], site=item['site'], url=f"{BASE}/{item['port']}",
                            white=item['white'], black=item['black'], count=-1, result=None,
                            fens=[], moves=[], san=[], info=[], pgn_at=0.0)
            else:
                game = dict(game)
            if item['moveCount'] != game['count']:
                # The first sight of a game, or the first after a gap, falls somewhere inside a move.
                late = game['count'] < 0 or time.time() - self.checked > 3 * LIVE
                game['step'] = step(game['fen'], item['fen']) if item['moveCount'] == game['count'] + 1 and not late else None
                spent = 0 if late else time.time() - game['since']  # by the mover, until its score says exactly
                game.update(count=item['moveCount'], since=time.time(), late=late, spent=spent)
            game.update(fen=item['fen'], opening=item['opening'], tried=False,
                        clock=dict(white=item['whiteTime'], black=item['blackTime']))
            running[key] = game
            if slug not in self.events and re.fullmatch(r'\w[\w.+ -]*', slug):
                with self.lock:
                    self.events[slug] = Event(slug)
        with self.lock:
            self.running = running
        for event in self.events.values():
            if event.slug in on and not event.on:
                event.due = {job: min(due, time.monotonic()) for job, due in event.due.items()}
            event.on = event.slug in on

    def tables(self, now):
        """One request for a table that is due, or else for a finished game whose result we lack."""
        for event in sorted(self.events.values(), key=lambda e: not e.on):
            for job, due in event.due.items():
                if now >= due:
                    self.next_table = now + 1
                    event.refresh(job)
                    return
        games = [(date, name, event) for event in self.events.values() for name, date in (event.files or {}).items()
                 if (event.slug, name, date) not in self.scores]
        for date, name, event in sorted(games, key=lambda g: g[0], reverse=True):
            if self.finished(event, name, date):
                return

    def finished(self, event, name, date):
        """Loads a finished game; true when the site was asked for it."""
        key = event.slug, name, date
        with self.loading:
            if key in self.scores:
                return False
            path = CACHE / event.slug / (hashlib.blake2s(repr(key).encode(), digest_size=12).hexdigest() + '.pgn')
            asked = not path.is_file()
            if asked:
                self.next_table = time.monotonic() + LIVE
                text = fetch(f'/pgns/{quote(event.slug)}/{quote(name)}')
                if text is None:
                    raise ValueError(f'{name} is gone')
                CACHE.mkdir(mode=0o700, exist_ok=True)
                path.parent.mkdir(exist_ok=True)
                part = path.with_suffix('.part')
                part.write_text(text, encoding='utf-8')
                part.replace(path)
            else:
                text = path.read_text(encoding='utf-8')
            score = replay(text)
            with self.lock:
                self.scores[key] = score
            return asked

    def game(self, identity):
        """A finished game from our lists, or None for one that is not there."""
        slug, _, name = identity.partition('/')
        event = self.events.get(slug)
        date = (event.files or {}).get(name) if event else None
        if date is None:
            return None
        self.finished(event, name, date)
        return dict(self.scores[slug, name, date], id=identity, time=date, site=event.site)


live = Live()
