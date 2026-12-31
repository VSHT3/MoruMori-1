#!/usr/bin/env python3
"""Capture the completed contests of a single search, over warm self-play positions.

Usage: collect_races.py ENGINE DIRECTORY TRAIN... --held HELD... [--count 3072]
No games are played. Every trajectory gets a fresh table at the previous root.
"""

import argparse
import hashlib
import json
import os
import subprocess
from pathlib import Path

from decision_yield import exclude, identities, records

WARM, END = 40_000, 640_000


class Engine:
    def __init__(self, path, net=None, record=False):
        env = os.environ.copy()
        for key in ('MORUMORI_NET', 'MORUMORI_CONTEST'):
            env.pop(key, None)
        if net:
            env['MORUMORI_NET'] = str(Path(net).resolve())
        if record:
            env['MORUMORI_CONTEST'] = '1'
        self.process = subprocess.Popen([str(Path(path).resolve())], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        text=True, bufsize=1, env=env)
        self.send('setoption name Hash value 32')
        self.send('isready')
        for line in self.lines('readyok'):
            pass

    def send(self, command):
        print(command, file=self.process.stdin, flush=True)

    def lines(self, end):
        for line in self.process.stdout:
            if line.startswith('info string') and any(w in line for w in ('illegal', 'invalid', 'error', 'refused')):
                raise ValueError(line.strip())
            yield line
            if line.startswith(end):
                return
        raise RuntimeError(f'no {end} from engine ({self.process.poll()})')

    def search(self, position, nodes, clear=True):
        if clear:
            self.send('ucinewgame')
        self.send('position ' + position)
        self.send(f'go nodes {nodes}')
        text, results = [], []
        for line in self.lines('bestmove'):
            if line.startswith('info string race '):
                text.append(line[17:].strip())
            if line.startswith('info depth ') and 'bound ' not in line:
                t = line.split()
                k = t.index('score')
                score = int(t[k+2])
                if t[k+1] == 'mate':
                    score = 32000 - score if score > 0 else -32000 - score
                # The engine reports a terminal as `depth 0 score mate 0`
                # or `depth 0 score cp 0`, without a node count or line.
                searched = int(t[t.index('nodes')+1]) if t[2] != '0' else 0
                results.append((int(t[2]), searched, score, t[t.index('pv')+1] if 'pv' in t else ''))
        return line.split()[1], results, text

    def close(self):
        if self.process.poll() is None:
            self.send('quit')
        assert self.process.wait(10) == 0


def positions(files, blocked):
    seen = set(blocked)
    for r in records(files):
        game, root, at = identities(r)
        if any(key in seen for key in (game, root, at)):
            continue
        seen.update((game, root, at))
        yield game, r['pos'], r['at']


def parse(line):
    fields = line.split(' |')
    head = fields[0].split()
    integer = lambda x: int(x) if x.lstrip('-').isdigit() else x
    depth, nodes, score, best, own, spent, rounds, last = map(integer, head[:8])
    moves = [list(map(integer, m.split())) for m in fields[1:]]
    assert all(len(m)==11 for m in moves)
    assert any(m[0]==best and m[1]==score for m in moves), line
    assert sum(m[2] for m in moves) <= spent <= nodes
    return [depth,nodes,score,best,own,spent,rounds,last,head[8:],moves]


def collect(engine, roots, path, count, reference):
    done = 0
    if path.exists():
        with open(path) as old:
            for row in old:
                assert tuple(json.loads(row)[0]) == next(roots)[0]
                done += 1
    with path.open('a') as out:
        while done < count:
            game, warm, root = next(roots)
            engine.search(warm,WARM)
            final, estimates, text = engine.search(root,END,False)
            turns = [parse(line) for line in text]
            assert len(turns)==len(estimates) and turns
            assert all((t[0],t[1],t[3]) == (e[0],e[1],e[3]) for t,e in zip(turns,estimates))
            if done < 3:
                reference.search(warm,WARM)
                base, checks, _ = reference.search(root,END,False)
                assert (base, checks) == (final, estimates), (game,base,final)
            name = hashlib.sha256(repr(game).encode()).hexdigest()
            print(json.dumps([game,name,root,final,turns],separators=(',',':')), file=out, flush=True)
            done += 1
            if done%256 == 0 or done == count:
                print(path,done,flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('engine')
    p.add_argument('directory',type=Path)
    p.add_argument('train',nargs='+')
    p.add_argument('--held',nargs='+',required=True)
    p.add_argument('--reference',required=True)
    p.add_argument('--count',type=int,default=3072)
    a = p.parse_args()
    a.directory.mkdir(parents=True,exist_ok=True)
    engine = Engine(a.engine,record=True)
    ref = Engine(a.reference)
    try:
        collect(engine,positions(a.train,()),a.directory/'development.jsonl',a.count,ref)
        collect(engine,positions(a.held,exclude(a.train)),a.directory/'audit.jsonl',a.count,ref)
    finally:
        ref.close()
        engine.close()


if __name__ == '__main__':
    main()
