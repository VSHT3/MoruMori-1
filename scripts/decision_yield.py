#!/usr/bin/env python3
"""Price another block of work from complete search trajectories, without playing games.

Input: JSONL from the stop-rule collector. Only self-play training records, never match
positions. A label is earned on the board after a move, with a fresh search on each board.
An observation is only what was known at a completed iteration, never the final answer.

Run `decision_yield.py fit TRAIN... --out PLAN` and then `decision_yield.py test
TRAIN... --held HELD... --out PLAN`. The fit is deterministic and repeated for test.
Numpy and scikit-learn are for the offline fit; the player never imports them.
"""

import argparse
import hashlib
import json
import math
import re
from pathlib import Path

import numpy as np
from sklearn.ensemble import HistGradientBoostingRegressor

FIRST = 15_000
LONG = 1_600_000
BUDGETS = (100_000, 200_000)


def expected(score):
    return 100 / (1 + math.exp(-max(-3000, min(3000, score)) / 85))


def states(it):
    """Only a prefix of the search. Identity of a move matters only within this root."""
    leading, last, spent, scores = {}, {}, {}, []
    previous, seen, first, held, changes, running = 0, None, 0, 0, 0, 0
    for dep, n, cp, move, own, new, rival, other, low, high, ev, corr, legal in it:
        val = expected(cp)
        last_val = scores[-1] if scores else val
        scores.append(val)
        delta = n - previous
        if move != seen:
            first, held = previous, 0
            changes += 1
            seen = move
        held += 1
        leading[move] = leading.get(move, 0) + 1
        last[move] = dep
        running = running * 0.5 + (held == 1)
        recent = scores[-6:]
        spread = max(recent) - min(recent)
        distance = sum(abs(a - b) for a, b in zip(recent, recent[1:]))
        share = own / n
        rest = max(1, n - own)
        rival_known = rival in spent
        rival_change = other - spent.get(rival, other)
        # The old rule knows the level. How that share is moving, which
        # rival is absorbing new work, and the pressure since the last
        # change of lead describe the trajectory even at identical levels.
        baseline = (1.10 - share) * 0.74 * math.sqrt(max(3, spread * 10))
        observation = (
            math.log(n), math.log(baseline), share, spread, abs(val - 50), val - 50,
            math.log(max(1, delta)), new / delta, new / delta - share, other / n,
            other / rest, (rest - other) / n, float(rival_known), rival_change / delta,
            rival_change / max(1, other), (delta - new - rival_change) / delta,
            math.log(rest), math.log1p(other), math.log1p(legal), dep, held,
            changes, len(leading), running, first / n, leading[move] / dep,
            leading.get(rival, 0), dep - last.get(rival, 0), low, high,
            val - last_val, abs(val - last_val), val - recent[0], distance,
            (val - min(recent)) / max(0.01, spread), spread / max(0.01, distance),
            0 if abs(ev) > 30_000 else val - expected(ev), abs(corr), abs(ev) > 30_000,
        )
        if n >= FIRST:
            yield n, move, observation, cp
        previous = n
        spent.clear()  # differences refer to this iteration, not the last sighting
        spent[move], spent[rival] = own, other


def records(files):
    for path in files:
        with open(path) as stream:
            for line in stream:
                r = json.loads(line)
                if re.fullmatch(r'[\w-]+-n(?:3600-v030b|5000-v029)-\d{8}T\d{6}Z\.bin', r['src']) and r['iters'][0][12] > 1:
                    yield r


def board_id(fen):
    """Piece placement plus side only. Exclude even if rights or counters differ."""
    _, placement, side, _, _, _, _, *suffix = fen.split()
    board = {}
    for rank, row in zip('87654321', placement.split('/')):
        col = 0
        for ch in row:
            if ch.isdigit():
                col += int(ch)
            else:
                board['abcdefgh'[col]+rank] = ch
                col += 1
        assert col == 8
    for m in suffix[1:]:
        origin, dest = m[:2], m[2:4]
        piece = board.pop(origin)
        if piece.lower() == 'p' and m[0] != m[2] and dest not in board:
            board.pop(m[2]+m[1])  # en passant
        if piece.lower() == 'k' and abs(ord(m[0])-ord(m[2])) == 2:
            rook, end = ('h', 'f') if m[2] == 'g' else ('a', 'd')
            board[end+m[1]] = board.pop(rook+m[1])
        board[dest] = piece if len(m) == 4 else (m[4].upper() if side=='w' else m[4])
        side = 'b' if side == 'w' else 'w'
    return side, tuple(sorted(board.items()))


def identities(r):
    return (r['src'], r['game']), board_id(r['pos']), board_id(r['at'])


def exclude(files):
    return {key for r in records(files) for key in identities(r)}


class Sample:
    def __init__(self, files, blocked=()):
        self.files = files
        self.keys, self.cases = [], []
        excluded = set(blocked)
        for r in records(files):
            game, root, at = identities(r)
            if game in excluded or root in excluded or at in excluded:
                continue
            turns = list(states(r['iters']))
            if not turns or turns[0][0] > BUDGETS[0] * 4:
                continue
            assert all(y[0] > x[0] for x, y in zip(turns, turns[1:]))
            # No judgement is needed if every eligible decision is identical.
            if not r['judge']:
                assert all(move == r['final'] for _, move, _, _ in turns)
                values = {r['final']: 0}
            else:
                values = {m: sum(expected(z[2]) for z in t[-2:]) / min(2, len(t)) if t
                          else (100 if r['iters'][-1][2] >= 30000 else 50)
                          for m, t in r['judge'].items()}
            gap = [values[r['final']] - values[m] for _, m, _, _ in turns]
            band = (abs(turns[0][3]) > 40) + (abs(turns[0][3]) > 120)
            self.cases.append((turns, gap, r['final'], band))
            self.keys.append(game)
            excluded.update((game, root, at))
        self.build()

    def subset(self, keep):
        obj = object.__new__(Sample)
        obj.files = self.files
        obj.cases = [self.cases[i] for i in keep]
        obj.keys = [self.keys[i] for i in keep]
        obj.build()
        return obj

    def build(self):
        if len(self.cases) < 3:
            raise ValueError('Not enough independent self-play positions')
        n = len(self.cases)
        k = max(len(t) for t, *_ in self.cases)
        self.work = np.full((n, k), LONG, dtype=np.int64)
        self.gap = np.empty((n, k))
        self.diff = np.zeros((n, k))
        self.band = np.empty(n, dtype=int)
        self.features, self.y, self.owner = [], [], []
        for i, (turns, gap, final, band) in enumerate(self.cases):
            self.band[i] = band
            self.gap[i] = gap[-1]
            self.diff[i] = turns[-1][1] != final
            for j, (nodes, move, features, _) in enumerate(turns):
                self.work[i,j], self.gap[i,j], self.diff[i,j] = nodes, gap[j], move != final
                self.owner.append((i,j))
                self.features.append(features)
                # Local value: benefit of continuing this same trajectory,
                # not the size of a jump in its score. Price two consecutive
                # horizons so a discovery need not come in the next round.
                future = []
                for charge in (2,4):
                    end = j
                    while end + 1 < len(turns) and turns[end+1][0] <= nodes * charge:
                        end += 1
                    future.append(gap[end])
                self.y.append((gap[j], gap[j] - sum(future)/2, move != final))
        self.features = np.asarray(self.features)
        self.y = np.asarray(self.y)
        self.owner = tuple(np.asarray(self.owner).T)
        self.base = self.features[:,1] - self.features[:,0]

    def schedule(self, index, mean, hard=None):
        """Replay both rules at the same mean work in each score band.

        Each decision buys the next completed iteration or hits the hard
        limit first. If interrupted we keep the last *completed* decision,
        for both sides. A planned budget cannot skip earlier iterations.
        Equal priorities are mixed at one price to match the budget exactly;
        neither moves nor judge scores enter that calculation.
        """
        cap = int(hard or 4*mean)
        if cap > LONG:
            raise ValueError('budget above the logged horizon')
        index_grid = np.full_like(self.gap, -np.inf)
        index_grid[self.owner] = index
        price = np.minimum.accumulate(index_grid, axis=1)
        nodes = np.minimum(self.work, cap)
        if (nodes[:, 0] > mean).all():
            raise ValueError('not enough budget for the first decision')
        widths = np.diff(np.column_stack((nodes,np.full(len(nodes),cap))),axis=1)
        out = np.empty((len(nodes), 3))
        for b in np.unique(self.band):
            keep = self.band == b
            x,w = price[keep], widths[keep]
            live = w>0
            z = x[live]
            order = np.argsort(-z)
            cum = w[live][order].cumsum()
            left = int(keep.sum()*mean - nodes[keep,0].sum())
            assert 0 < left <= cum[-1]
            bar = z[order[cum.searchsorted(left)]]
            less = x>bar
            tie = x==bar
            ratio = (left - w[less].sum()) / w[tie].sum()
            work = nodes[keep,0] + np.sum(w*(less+ratio*tie),axis=1)
            assert abs(work.mean()-mean) < 1e-5
            out[keep,0] = work
            for col,data in [(1,self.gap),(2,self.diff)]:
                # Changes of choice are credited at completion, not at launch.
                delta = np.diff(data[keep],axis=1)
                done = self.work[keep,1:] <= cap
                out[keep,col] = data[keep,0] + np.sum(delta * done * (less[:,:-1]+ratio*tie[:,:-1]),axis=1)
        return out

    def informed(self):
        # Knows only whether the current move will survive. It must pay all
        # the work up to its first appearance; ties fill the remaining budget.
        return np.where(self.diff[self.owner] > 0, 1, 0) - self.features[:,0]/100


def margin(x):
    return f'{x.mean():+.4f} +/- {1.96*x.std(ddof=1)/math.sqrt(len(x)):.4f}'


def report(data, rankings):
    print(len(data.cases),'independent positions;',len(data.y),'iterations')
    outcomes = {}
    for b in BUDGETS:
        old = data.schedule(data.base,b)
        richer = data.schedule(data.base,int(1.4*b))
        print(f'{b}: base loss {old[:,1].mean():.4f}, 1.4x loss {richer[:,1].mean():.4f}, gain {margin(old[:,1]-richer[:,1])}')
        for name,seq in rankings.items():
            got = data.schedule(seq,b)
            delta = old[:,1]-got[:,1]
            outcomes.setdefault(name,[]).append(delta)
            print(f'  {name:16s} gap {got[:,1].mean():.4f} gain {margin(delta)}; final agreement {100*(1-got[:,2].mean()):.2f}% (change {100*(old[:,2]-got[:,2]).mean():+.2f}); work {got[:,0].mean():.1f}')
    for name,pairs in outcomes.items():
        print(f'  {name:16s} pooled gain {margin(np.mean(pairs,axis=0))}')
    return {name:np.mean(pairs,axis=0) for name,pairs in outcomes.items()}


def rates(train, test):
    """Separate the probability of changing one's mind from the value of doing it."""
    mask = train.features[:,0] < math.log(LONG/4)
    x, (gap,local,changed) = train.features[mask],train.y[mask].T
    def fit(y,loss='poisson'):
        model=HistGradientBoostingRegressor(loss=loss,max_iter=70,learning_rate=0.07,max_leaf_nodes=9,
                                          l2_regularization=4,min_samples_leaf=150,early_stopping=False,random_state=0)
        model.fit(x,y)
        return model.predict(test.features)
    work = test.features[:,0]
    # A rare late move worth a whole game should not by itself set a price.
    benefit = fit(gap.clip(0,10)) - fit((-gap).clip(0,10))
    near = fit(local.clip(0,10)) - fit((-local).clip(0,10))
    return {'event':np.log(fit(changed).clip(0.001,1))-work,
            'repair':np.log(benefit.clip(0.012))-work,
            'block':np.log(near.clip(0.012))-work}


def folds(data):
    assignment=np.array([int.from_bytes(hashlib.sha256(repr(key).encode()).digest()[:4],'big')%4 for key in data.keys])
    scores={}
    for k in range(4):
        train=data.subset(np.where(assignment!=k)[0]);test=data.subset(np.where(assignment==k)[0])
        for name,price in rates(train,test).items():
            scores.setdefault(name,np.empty(len(data.y)))[assignment[data.owner[0]]==k]=price
    return scores


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('stage',choices=['fit','test'])
    p.add_argument('train',nargs='+')
    p.add_argument('--held',nargs='+')
    p.add_argument('--out',required=True,type=Path)
    a=p.parse_args()
    train=Sample(a.train)
    manifest={Path(f).name:hashlib.file_digest(open(f,'rb'),'sha256').hexdigest() for f in a.train}
    if a.stage=='fit':
        scores=folds(train)
        plans={f'{name}:{weight}': (1-weight)*train.base + weight*values
               for name,values in scores.items() for weight in [0.35,0.7,1.]}
        comparison=report(train,{'current':train.base,'informed':train.informed(),**plans})
        selected=max(plans,key=lambda key:comparison[key].mean())
        print('selected on training folds:',selected)
        a.out.write_text(json.dumps({'files':manifest,'policy':selected},indent=2))
    else:
        config=json.loads(a.out.read_text())
        if not a.held or config['files']!=manifest: p.error('supply held logs and original train files')
        held=Sample(a.held,exclude(a.train))
        name,w=config['policy'].split(':');weight=float(w)
        chosen=weight*rates(train,held)[name]+(1-weight)*held.base
        report(held,{'current':held.base,'informed':held.informed(),config['policy']:chosen})

if __name__=='__main__':
    main()
