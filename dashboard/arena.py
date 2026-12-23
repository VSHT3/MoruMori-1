"""Released versions and a board to play them, or watch them play each other.

Each tag v<version> is built once into engines/v<version>/ from `git archive`,
so the binary carries the network that was bundled at that tag. Legality,
positions and check come from the engine itself (`go perft 1`, `d`, `eval`),
so the dashboard keeps no move generator of its own.
"""
import os
import re
import shutil
import subprocess
import tarfile
import threading
from io import BytesIO
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ENGINES = ROOT / 'engines'
NAME = 'MoruMori-1'
HUMAN = 'human'
START = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1'


def _tags():
    out = subprocess.run(['git', 'tag', '--list', 'v*'], cwd=ROOT, capture_output=True, text=True).stdout
    tags = [t for t in out.split() if re.fullmatch(r'v\d+\.\d+\.\d+', t)]
    return sorted(tags, key=lambda t: tuple(map(int, t[1:].split('.'))), reverse=True)


def binary(tag):
    return ENGINES / tag / NAME


def _gauntlet(entry):
    """The local CCRL-scale estimate a HISTORY entry reports from scripts/gauntlet.sh, or None.

    The figures are the bold "NNNN +/- M on the scale of the CCRL Blitz list and NNNN +/- M
    on that of the 40/15 list". The opponents, clock and games are those of the table rows
    whose scale columns are not in brackets: the matches the figures count. Since 0.2.9 the
    table pairs the version with the one before on the same openings (wins, losses, draws,
    both scores, one scale column), and the clock stands in the text above it.
    """
    for bold in re.findall(r'\*\*(.+?)\*\*', ' '.join(entry.split())):
        blitz = re.search(r'(\d{4}) \+/- (\d+) on the scale of the CCRL Blitz list', bold)
        standard = re.search(r'(\d{4}) \+/- (\d+) on (?:the scale|that) of the (?:CCRL )?40/15 list', bold)
        if blitz and standard:
            break
    else:
        return None
    rows = re.findall(r'^\s*\| (.+?) \(\d{4}, \d{4}\) \| (\S+) \| (\d+) \| \d+, \d+, \d+ \| [\d.]+% \| \d{4} \| \d{4} \|\s*$',
                      entry, re.M)
    if not rows:
        clock = re.search(r'real\s+clock\s+(\d[\d.+/]*\d)', entry)
        paired = re.findall(r'^\s*\| (.+?) \(\d{4}, \d{4}\) \| (\d+), (\d+), (\d+) \| [\d.]+% \| [\d.]+% \| \d{4} \|\s*$',
                            entry, re.M)
        rows = [(name, clock and clock[1], sum(map(int, results))) for name, *results in paired]
    return dict(blitz=dict(elo=int(blitz[1]), margin=int(blitz[2])),
                standard=dict(elo=int(standard[1]), margin=int(standard[2])),
                opponents=[name for name, _, _ in rows],
                tc=', '.join(dict.fromkeys(tc for _, tc, _ in rows if tc)) or None,
                games=sum(int(games) for _, _, games in rows) or None)


def _gain(text):
    """The Elo and margin of a bold "+NN +/- M Elo" as numbers, or None for each."""
    found = re.fullmatch(r'([+-]?\d+(?:\.\d+)?) \+/- (\d+(?:\.\d+)?)(?: Elo)?', text.strip())
    return dict(gain=float(found[1]) if found else None, margin=float(found[2]) if found else None)


def models():
    """One entry per tag, newest first, with the figures its HISTORY.md entry reports."""
    history = (ROOT / 'HISTORY.md').read_text()
    estimates = {v: int(e) for e, v in re.findall(r'about (\d{4}) for (\d+\.\d+\.\d+)', history)}
    sections = dict(re.findall(r'^### (\d+\.\d+\.\d+) \(([^)]*)\)', history, re.M))
    result = []
    for tag in _tags():
        version = tag[1:]
        match = re.search(rf'^### {re.escape(version)} .*?(?=^### |^## |\Z)', history, re.M | re.S)
        text = match[0] if match else ''
        flat = ' '.join(text.split())
        paragraphs = [p for p in text.split('\n\n')[1:] if p.strip() and not p.lstrip().startswith('-')]
        previous = re.search(r'Against (\d+\.\d+\.\d+) on the clock: \*\*([^*]+)\*\* \((\d+) wins, (\d+) losses, (\d+) draws; (\d+) games at (\d[\d.+/]*\d)', flat)
        baseline = re.search(r'hand-written evaluation \(`scripts/elo.sh`\): \*\*([^*]+)\*\*', flat)
        # "trained on N positions", or since 0.2.7 the count in the entry's "- Network:" item.
        trained = re.findall(r'trained on ([\d.]+[MB]) positions', flat) or \
            re.findall(r'- Network: (?:(?! - ).)*?\b([\d.]+[MB]) positions', flat)
        bench = re.findall(r'Bench (\d+)', flat)
        stockfish = None
        if version in estimates:
            row = re.search(rf'^\s*\| {re.escape(version)} \|(.*)$', history, re.M)
            games = sum(int(a) + int(b) + int(c) for a, b, c in re.findall(r'\((\d+)(?: wins)?, (\d+)(?: losses)?, (\d+)(?: draws)?\)', row[1])) if row else None
            stockfish = dict(elo=estimates[version], games=games, opponent='Stockfish 19 (UCI_Elo limited)', tc='5+0.05')
        result.append(dict(
            tag=tag, version=version, date=sections.get(version),
            summary=' '.join(paragraphs[0].split()) if paragraphs else '',
            positions=trained[-1] if trained else None,
            bench=int(bench[-1]) if bench else None,
            previous=previous and dict(opponent=previous[1], elo=previous[2].replace('+/-', '±').replace(' Elo', ''),
                                       **_gain(previous[2]), wins=int(previous[3]), losses=int(previous[4]),
                                       draws=int(previous[5]), games=int(previous[6]), tc=previous[7]),
            baseline=baseline and baseline[1].replace('+/-', '±').replace(' Elo', ''),
            stockfish=stockfish, ccrl=_gauntlet(text), built=binary(tag).is_file()))
    return result


_building = threading.Lock()


def build(tag):
    """Build the tagged source with this machine's toolchain; the bundled net comes from the tag."""
    with _building:
        if binary(tag).is_file():
            return
        if tag not in _tags():
            raise ValueError(f'unknown version {tag}')
        source = ENGINES / tag / 'src'
        shutil.rmtree(source, ignore_errors=True)
        source.mkdir(parents=True)
        archive = subprocess.run(['git', 'archive', '--format=tar', tag], cwd=ROOT, capture_output=True, check=True).stdout
        with tarfile.open(fileobj=BytesIO(archive)) as tar:
            tar.extractall(source, filter='data')
        cargo = shutil.which('cargo') or str(Path.home() / '.cargo/bin/cargo')
        # Run inside the source tree so its .cargo/config.toml (target-cpu=native) applies.
        subprocess.run([cargo, 'build', '--release', '--quiet'], cwd=source, check=True,
                       env={**os.environ, 'CARGO_TARGET_DIR': str(ENGINES / tag / 'target')})
        shutil.copy2(ENGINES / tag / 'target/release' / NAME, binary(tag))


class Engine:
    def __init__(self, path, threads=1, hash_mb=64):
        self.proc = subprocess.Popen([str(path)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     text=True, bufsize=1)
        self.busy = threading.Lock()  # one reader of stdout at a time
        self.send(f'setoption name Threads value {threads}', f'setoption name Hash value {hash_mb}')
        self.until(lambda line: line == 'readyok', 'isready')

    def send(self, *lines):
        self.proc.stdin.write(''.join(line + '\n' for line in lines))
        self.proc.stdin.flush()

    def until(self, done, *commands, each=None):
        with self.busy:
            return self._until(done, commands, each)

    def _until(self, done, commands, each):
        self.send(*commands)
        lines = []
        while True:
            line = self.proc.stdout.readline()
            if not line:
                raise RuntimeError('engine exited')
            line = line.rstrip('\n')
            lines.append(line)
            if each:
                each(line)
            if done(line):
                return lines

    def position(self, moves):
        return 'position startpos' + (' moves ' + ' '.join(moves) if moves else '')

    def best(self, moves, seconds, report=None):
        """The move, with the depth and score of the last finished iteration.

        `report`, if given, receives each iteration's depth and score while the search runs.
        """
        def each(line):
            if line.startswith('info depth') and ' score ' in line:
                report(_info(line))
        lines = self.until(lambda l: l.startswith('bestmove'), self.position(moves),
                           f'go movetime {int(seconds * 1000)}', each=report and each)
        info = next((l for l in reversed(lines) if l.startswith('info depth') and ' score ' in l), '')
        return lines[-1].split()[1], _info(info)

    def inspect(self, moves):
        """Legal moves, FEN and whether the side to move is in check, by asking the engine."""
        lines = self.until(lambda l: l == 'readyok', self.position(moves), 'go perft 1', 'd', 'eval', 'isready')
        legal = [l.split(':')[0] for l in lines if re.fullmatch(r'[a-h][1-8][a-h][1-8][qrbn]?: \d+', l)]
        fen = next(l[4:] for l in lines if l.startswith('fen '))
        return legal, fen, any(l.startswith('in check') for l in lines)

    def close(self):
        try:
            self.send('quit')
            self.proc.wait(2)
        except (OSError, subprocess.TimeoutExpired):
            self.proc.kill()


def _info(line):
    depth = re.search(r' depth (\d+)', line)
    score = re.search(r' score (cp|mate) (-?\d+)', line)
    return dict(depth=depth and int(depth[1]), score=score and (score[1], int(score[2])))


def board(fen):
    squares = {}
    for i, row in enumerate(fen.split()[0].split('/')):
        f = 0
        for c in row:
            if c.isdigit():
                f += int(c)
            else:
                squares['abcdefgh'[f] + str(8 - i)] = c
                f += 1
    return squares


def san(fen, legal, move, check, mate):
    squares = board(fen)
    piece = squares[move[:2]].upper()
    capture = move[2:4] in squares or (piece == 'P' and move[0] != move[2])
    if piece == 'K' and abs(ord(move[0]) - ord(move[2])) == 2:
        text = 'O-O' if move[2] == 'g' else 'O-O-O'
    elif piece == 'P':
        text = (move[0] + 'x' if capture else '') + move[2:4] + ('=' + move[4].upper() if len(move) > 4 else '')
    else:
        rivals = [m for m in legal if m != move and m[2:4] == move[2:4] and squares[m[:2]].upper() == piece]
        hint = ''
        if rivals:
            if all(m[0] != move[0] for m in rivals):
                hint = move[0]
            elif all(m[1] != move[1] for m in rivals):
                hint = move[1]
            else:
                hint = move[:2]
        text = piece + hint + ('x' if capture else '') + move[2:4]
    return text + ('#' if mate else '+' if check else '')


def draw_reason(fens):
    fen = fens[-1].split()
    if int(fen[4]) >= 100:
        return 'fifty-move rule'
    key = ' '.join(fen[:4])
    if sum(' '.join(f.split()[:4]) == key for f in fens) >= 3:
        return 'threefold repetition'
    pieces = [c for c in fen[0] if c.isalpha() and c not in 'kK']
    if not pieces or (len(pieces) == 1 and pieces[0] in 'bBnN'):
        return 'insufficient material'
    return None


class Arena:
    """One game at a time. Sides are 'human' or a version tag."""

    def __init__(self):
        self.lock = threading.Lock()
        self.serial = 0
        self.engines = {}
        self.referee = None
        self.state = dict(serial=0, white=HUMAN, black=None, movetime=2.0, moves=[], san=[], fen=START,
                          fens=[START], legal=[], check=False, result=None, reason=None, info={}, evals=[],
                          thinking=None, live=None, status='idle', error=None)

    def snapshot(self):
        with self.lock:
            s = dict(self.state)
            human_turn = not s['result'] and s['status'] == 'playing' and s[self._side(s['fen'])] == HUMAN
            s['legal'] = s['legal'] if human_turn else []
            return s

    @staticmethod
    def _side(fen):
        return 'white' if fen.split()[1] == 'w' else 'black'

    def new(self, white, black, movetime):
        tags = set(_tags())
        for side in (white, black):
            if side != HUMAN and side not in tags:
                raise ValueError(f'unknown player {side}')
        with self.lock:
            self.serial += 1
            serial = self.serial
            for engine in self.engines.values():
                engine.send('stop')
            self.state = dict(serial=serial, white=white, black=black, movetime=max(0.1, min(float(movetime), 60.0)),
                              moves=[], san=[], fen=START, fens=[START], legal=[], check=False, result=None,
                              reason=None, info={}, evals=[], thinking=None, live=None, status='building', error=None)
        threading.Thread(target=self._run, args=(serial,), daemon=True).start()

    def _run(self, serial):
        try:
            players = {s for s in (self.state['white'], self.state['black']) if s != HUMAN}
            for tag in sorted(players):
                build(tag)
            newest = _tags()[0]
            build(newest)
            threads = max(1, ((os.cpu_count() or 2) - 2) // max(1, len(players)))
            with self.lock:
                if serial != self.serial:
                    return
                for tag in list(self.engines):
                    if tag not in players:
                        self.engines.pop(tag).close()
                for tag in players:
                    if tag not in self.engines:
                        self.engines[tag] = Engine(binary(tag), threads, 128)
                    self.engines[tag].send('ucinewgame')
                if self.referee is None:
                    self.referee = Engine(binary(newest), 1, 1)
                self._refresh()
                self.state['status'] = 'playing'
            self._engines_move(serial)
        except Exception as error:  # surfaced on the board instead of killing the thread silently
            with self.lock:
                if serial == self.serial:
                    self.state.update(status='error', error=str(error))

    def _refresh(self):
        s = self.state
        legal, fen, check = self.referee.inspect(s['moves'])
        s.update(legal=legal, fen=fen, check=check)
        if len(s['fens']) < len(s['moves']) + 1:
            s['fens'].append(fen)
        if not legal:
            s['result'] = ('0-1' if s['fen'].split()[1] == 'w' else '1-0') if check else '1/2-1/2'
            s['reason'] = 'checkmate' if check else 'stalemate'
        elif reason := draw_reason(s['fens']):
            s['result'], s['reason'] = '1/2-1/2', reason

    def _push(self, move):
        s = self.state
        before, legal = s['fen'], s['legal']
        s['moves'].append(move)
        self._refresh()
        s['san'].append(san(before, legal, move, s['check'], s['reason'] == 'checkmate'))

    def _engines_move(self, serial):
        while True:
            with self.lock:
                s = self.state
                if serial != self.serial or s['result'] or s['status'] != 'playing':
                    return
                side = self._side(s['fen'])
                player = s[side]
                if player == HUMAN:
                    return
                engine, moves, seconds = self.engines[player], list(s['moves']), s['movetime']
                s.update(thinking=side, live=None)

            def report(info):
                # Each finished depth of the running search, for the evaluation bar.
                with self.lock:
                    if serial == self.serial and s['moves'] == moves:
                        s['live'] = info
            move, info = engine.best(moves, seconds, report)
            with self.lock:
                if serial != self.serial or s['moves'] != moves:
                    return
                s.update(thinking=None, live=None)
                s['info'] = {**s['info'], side: info}
                # The search made at each position, by ply; None where you were to move.
                s['evals'].extend([None] * (len(moves) - len(s['evals'])))
                s['evals'].append(info)
                self._push(move)

    def move(self, uci):
        with self.lock:
            s = self.state
            if s['status'] != 'playing' or s['result'] or s[self._side(s['fen'])] != HUMAN or uci not in s['legal']:
                return
            self._push(uci)
            serial = self.serial
        threading.Thread(target=self._engines_move, args=(serial,), daemon=True).start()

    def undo(self):
        with self.lock:
            s = self.state
            if HUMAN not in (s['white'], s['black']) or s.get('thinking') or s['status'] != 'playing':
                return
            while s['moves']:
                s['moves'].pop()
                s['san'].pop()
                s['fens'].pop()
                if s[self._side(s['fens'][-1])] == HUMAN:
                    break
            del s['evals'][len(s['moves']):]
            s.update(result=None, reason=None)
            self._refresh()

    def stop(self):
        with self.lock:
            s = self.state
            if not s['result'] and s['status'] in ('playing', 'building'):
                s.update(result='*', reason='stopped')
            s.update(thinking=None, live=None)
            self.serial += 1
            s['serial'] = self.serial
            for engine in self.engines.values():
                engine.send('stop')


arena = Arena()
