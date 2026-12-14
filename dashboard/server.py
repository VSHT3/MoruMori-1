"""Run from any directory with python3 dashboard/server.py."""
import json
import hashlib
import os
import tomllib
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Lock
from urllib.parse import urlsplit

from matches import matches
from arena import arena, models
from measure import network
from rankings import rankings

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
lock = Lock()


class Journal:
    def __init__(self, path):
        self.path = Path(path)
        self.identity = None
        self.reset()

    def reset(self):
        self.offset = self.games = self.positions = self.first = 0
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
                self.first = self.first or int(timestamp)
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
    return dict(games=training.games, first=training.first, results=list(training.results),
                positions=training.positions, points=points, terminal=terminal.games,
                matches=matches())


def stats():
    package = tomllib.loads(Path('Cargo.toml').read_text())['package']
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
                models=models())


def stats_tag():
    # A conditional request avoids decoding every team snapshot on idle ticks.
    paths = [Path('Cargo.toml'), Path('data/source'), training.path, terminal.path, Path('HISTORY.md'),
             Path('.git/packed-refs'), *Path('.git/refs/tags').glob('*'), *Path('engines').glob('v*/MoruMori-1'),
             *Path('results').glob('*.json'), *Path('data/matches').glob('*.[pP][gG][nN]')]
    digest = hashlib.blake2s(digest_size=12)
    for path in sorted(paths):
        try:
            s = path.stat()
        except FileNotFoundError:
            continue
        digest.update(f'{path}:{s.st_ino}:{s.st_size}:{s.st_mtime_ns}'.encode())
    return '"' + digest.hexdigest() + '"'


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.headers.get('Host') not in ('127.0.0.1:8765', 'localhost:8765'):
            return self.send_error(403)
        tag = None
        if self.path == '/':
            body = (HERE / 'index.html').read_bytes()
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
        if self.headers.get('Host') not in ('127.0.0.1:8765', 'localhost:8765') or \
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
    with ThreadingHTTPServer(('127.0.0.1', 8765), Handler) as server:
        url = 'http://127.0.0.1:8765/'
        print(url, flush=True)
        webbrowser.open(url)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
