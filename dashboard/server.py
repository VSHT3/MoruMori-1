"""Run from any directory with python3 dashboard/server.py."""
import json
import hashlib
import os
import tomllib
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Lock
from urllib.parse import unquote, urlsplit

from matches import matches
from arena import arena, models
from live import live
from progress import against, rounds
from measure import network
from rankings import rankings
try:
    from fleet import fleet  # private (dashboard/fleet.py, not in the public repository)
except ImportError:
    fleet = None

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
BIND = '127.0.0.1'
PORT = int(os.environ.get('MORUMORI_DASHBOARD_PORT', 8765))
HOSTS = (f'{BIND}:{PORT}', f'localhost:{PORT}')
# Lines of the self-play journal further apart than this count as a pause, not generation time.
PAUSE = 600
lock = Lock()


class Journal:
    def __init__(self, path):
        self.path = Path(path)
        self.identity = None
        self.reset()

    def reset(self):
        self.offset = self.games = self.positions = self.first = self.last = self.active = 0
        self.paced = 0  # positions of the games that ended within PAUSE of the previous one
        self.results = [0, 0, 0]
        self.points = []
        self.step = 1

    def read(self):
        try:
            stream = self.path.open('rb')
        except FileNotFoundError:
            self.reset()
            return
        with stream:
            stat = os.fstat(stream.fileno())
            if self.identity != stat.st_ino or stat.st_size < self.offset:
                self.identity = stat.st_ino
                self.reset()
            stream.seek(self.offset)
            for line in stream:
                if not line.endswith(b'\n'):
                    break  # concurrent append, retry from this line next time
                timestamp, _, score, count = line.split(b',')
                stamp = int(timestamp)
                self.first = self.first or stamp
                if self.last and 0 <= stamp - self.last <= PAUSE:
                    self.active += stamp - self.last
                    self.paced += int(count)
                self.last = stamp
                self.results[int(score)] += 1
                self.games += 1
                self.positions += int(count)
                self.offset += len(line)
                if self.games % self.step == 0:
                    self.points.append((self.games, self.positions))
                    if len(self.points) == 512:
                        self.points = self.points[1::2]
                        self.step *= 2


training = Journal('data/selfplay.csv')
terminal = Journal('data/terminal.csv')


def local_stats():
    training.read()
    terminal.read()
    points = [(0, 0), *training.points]
    if points[-1][0] != training.games:
        points.append((training.games, training.positions))
    return dict(games=training.games, first=training.first, last=training.last, active=training.active, paced=training.paced,
                results=list(training.results),
                positions=training.positions, points=points, terminal=terminal.games,
                matches=matches())


def stats():
    package = tomllib.loads(Path('Cargo.toml').read_text())['package']
    releases = models()
    identity = Path('data/source')
    own = identity.read_text().strip() if identity.exists() else None
    sources = [local_stats()]
    for path in sorted(Path('results').glob('*.json')):
        if path.stem != own:
            sources.append(json.loads(path.read_text()))

    # Concatenate cumulative series in source order; never add our own snapshot twice.
    points = [(0, 0)]
    runs = []
    for source in sorted(sources, key=lambda s: s['first']):
        games, positions = points[-1]
        points.extend((games + g, positions + p) for g, p in source['points'][1:])
        runs.extend(source['matches'])
    return dict(name=package['name'], version=package['version'],
                games=points[-1][0], positions=points[-1][1], points=points,
                first=min((s['first'] for s in sources if s['first']), default=0),
                results=[sum(group) for group in zip(*(s['results'] for s in sources))],
                terminal=sum(s['terminal'] for s in sources),
                matches=sorted(runs, key=lambda r: (r['date'] or '', r.get('time', ''))),
                models=releases, against=against(releases[0]['version'], releases[0]['bench']) if releases else [],
                rounds=rounds(), target=target(),
                # Generation rate per machine: snapshots written before 'active' was recorded have none.
                generation=[dict(games=s['games'], positions=s['positions'], first=s['first'],
                                 last=s.get('last'), active=s.get('active'),
                                 paced=s.get('paced'), local=i == 0)
                            for i, s in enumerate(sources) if s['games']])


def target():
    """The goal on the CCRL Blitz scale from dashboard/target.json, or None without that file."""
    try:
        goal = json.loads((HERE / 'target.json').read_text())
        return dict(blitz=int(goal.get('blitz', 3700)), label=goal.get('label') or None)
    except (OSError, ValueError, TypeError, AttributeError):
        return None  # no file, or one that is not {"blitz": NNNN, "label": "..."}


def stats_tag():
    # A conditional request avoids decoding every team snapshot on idle ticks.
    paths = [Path('Cargo.toml'), Path('data/source'), HERE / 'target.json', training.path, terminal.path, Path('HISTORY.md'),
             Path('.git/packed-refs'), *Path('.git/refs/tags').glob('*'), *Path('engines').glob('v*/MoruMori-1'),
             *Path('results').glob('*.json'), *Path('data/matches').glob('*.[pP][gG][nN]')]
    digest = hashlib.blake2s(digest_size=12)
    for path in sorted(paths):
        try:
            s = path.stat()
        except (FileNotFoundError, NotADirectoryError):  # in a second work tree .git is a file
            continue
        digest.update(f'{path}:{s.st_ino}:{s.st_size}:{s.st_mtime_ns}'.encode())
    return '"' + digest.hexdigest() + '"'


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.headers.get('Host') not in HOSTS:
            return self.send_error(403)
        tag = None
        if self.path == '/':
            body = (HERE / 'index.html').read_bytes()
            room = HERE / 'room.html'  # private, with fleet.py: the compute room
            if fleet and room.is_file():
                body = body.replace(b'</html>', room.read_bytes() + b'</html>')
            mime = 'text/html'
        elif self.path in ('/stats', '/rankings', '/hardware', '/people', '/stockfish'):
            try:
                if self.path == '/stats':
                    tag = stats_tag()
                    if tag == self.headers.get('If-None-Match'):
                        self.send_response(304)
                        self.send_header('ETag', tag)
                        self.end_headers()
                        return
                    with lock:
                        body = json.dumps(stats()).encode()
                elif self.path == '/rankings':
                    body = json.dumps(rankings()).encode()
                elif self.path == '/hardware':
                    path = ROOT / 'data/benchmark.json'
                    local = path.is_file()
                    if not local:
                        path = HERE / 'benchmark.json'
                    body = json.dumps(dict(network=network(), local=local,
                                           bench=json.loads(path.read_text()))).encode()
                else:
                    body = (HERE / (self.path[1:] + '.json')).read_bytes()
            except (OSError, ValueError, IndexError) as error:
                self.log_error('%s', error)
                return self.send_error(503)
            mime = 'application/json'
        elif self.path == '/game':
            body = json.dumps(arena.snapshot()).encode()
            mime = 'application/json'
        elif self.path == '/live':
            body = json.dumps(live.snapshot()).encode()
            mime = 'application/json'
        elif self.path.startswith('/live/'):
            try:
                game = live.game(unquote(self.path[len('/live/'):]))
            except (OSError, ValueError) as error:
                self.log_error('%s', error)
                return self.send_error(503)
            if game is None:
                return self.send_error(404)
            body = json.dumps(game).encode()
            mime = 'application/json'
        elif fleet and urlsplit(self.path).path == '/fleet':
            # ?room keeps the read-only prober going; without it the last answer is returned as it is.
            body = json.dumps(fleet.snapshot(room=urlsplit(self.path).query == 'room')).encode()
            mime = 'application/json'
        else:
            return self.send_error(404)
        self.reply(body, mime, tag)

    def reply(self, body, mime='application/json', tag=None):
        self.send_response(200)
        self.send_header('Content-Type', mime + '; charset=utf-8')
        self.send_header('Content-Length', str(len(body)))
        if tag:
            self.send_header('ETag', tag)
        self.send_header('Cache-Control', 'no-cache' if tag else 'no-store')
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        # Only this page may drive the board: refuse other hosts and cross-site form posts.
        origin = self.headers.get('Origin')
        if self.headers.get('Host') not in HOSTS or \
                (origin and urlsplit(origin).netloc != self.headers.get('Host')):
            return self.send_error(403)
        try:
            data = json.loads(self.rfile.read(int(self.headers.get('Content-Length', 0))) or b'{}')
            if self.path == '/game/new':
                arena.new(data['white'], data['black'], data.get('movetime', 2))
            elif self.path == '/game/move':
                arena.move(data['uci'])
            elif self.path == '/game/undo':
                arena.undo()
            elif self.path == '/game/stop':
                arena.stop()
            else:
                return self.send_error(404)
        except (KeyError, TypeError, ValueError) as error:
            return self.send_error(400, str(error))
        self.reply(json.dumps(arena.snapshot()).encode())


    def log_request(self, code='-', size='-'):
        if code not in (200, 304):
            super().log_request(code, size)


if __name__ == '__main__':
    os.chdir(ROOT)
    with ThreadingHTTPServer((BIND, PORT), Handler) as server:
        url = f'http://{BIND}:{PORT}/'
        print(url, flush=True)
        webbrowser.open(url)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
