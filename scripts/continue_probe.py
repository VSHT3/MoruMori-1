#!/usr/bin/env python3
"""Is a paid independent challenge useful as a reason to keep thinking?

Run from the directory of the self-play replay files, with decision_yield.py and
challenge.py beside this script. Only the original search can choose the move.
The two probes are charged once at the first qualifying change of leader, before
any decision may use them. A third leader invalidates both probe scores.
"""

import argparse
import copy
import json
from pathlib import Path

import numpy as np

import challenge
import decision_yield as dy


def first_change(turns):
    start = turns[0][1]
    for i, (n, move, *_) in enumerate(turns[1:], 1):
        if move != start:
            return i, n, start, move
    return None


def difference(a, b):
    """Signed advantage of a. A single jump in its score doesn't suffice."""
    if not a or not b:
        return 0
    def avg(v):
        return sum(x[2] for x in v[-2:]) / min(2, len(v))
    last = a[-1][2] - b[-1][2]
    mean = avg(a) - avg(b)
    if last * mean <= 0:
        return 0
    return np.sign(last) * min(abs(last), abs(mean))


def triggers(data, cache):
    positions = challenge.positions(data)
    for key, (turns, *_) in zip(data.keys, data.cases):
        change = first_change(turns)
        if change is None or change[1] + challenge.FEE > 4 * max(dy.BUDGETS):
            yield None
            continue
        j, n, old, new = change
        pos = positions[key]
        yield j, n, old, new, difference(cache[pos, old], cache[pos, new])


def policy(data, facts, mean, scale):
    paid = copy.copy(data)
    paid.work = data.work.copy()
    change = np.zeros_like(data.gap)
    billed = np.zeros_like(data.work, dtype=bool)
    for i, ((turns, *_), signal) in enumerate(zip(data.cases, facts)):
        if signal is None:
            continue
        start, n, old, new, gap = signal
        if n + challenge.FEE > 4 * mean:
            continue
        paid.work[i, start:] += challenge.FEE
        billed[i, start:] = True
        evidence = gap / (scale + abs(gap))
        for j in range(start, len(turns)):
            move = turns[j][1]
            if move != new and move != old:
                break
            change[i,j] = evidence if move == new else -evidence
    # Score the scheduled search including verification time. The baseline's
    # share of nodes is a feature of the main search alone.
    price = data.base - np.log(paid.work[data.owner] / data.work[data.owner])
    return paid, price, change[data.owner], billed


def compare(data, facts, scale, strengths):
    pairs = {s:[] for s in strengths}
    target = []
    print('independent positions', len(data.cases))
    for b in dy.BUDGETS:
        old = data.schedule(data.base, b)
        richer = data.schedule(data.base, int(1.4*b))
        target.append(old[:,1] - richer[:,1])
        paid, price, change, billed = policy(data, facts, b, scale)
        print(f'{b}: ordinary loss {old[:,1].mean():.4f}, 1.4x gain {dy.margin(target[-1])}')
        for s in strengths:
            index = price + s * np.log(2) * change
            picked = paid.schedule(index,b)
            delta = old[:,1] - picked[:,1]
            pairs[s].append(delta)
            # A second replay with the identical schedule and a binary outcome
            # measures actual payment. Don't count unreached observations.
            ledger = copy.copy(paid)
            ledger.gap = billed.astype(float)
            paid_count = ledger.schedule(index,b)[:,1].sum()
            print(f'  {s}: gain {dy.margin(delta)}, calls {paid_count:.1f}, mean work {picked[:,0].mean():.1f}, '
                  f'long-move agreement change {100*(old[:,2]-picked[:,2]).mean():+.3f} points')
    means = {s:np.mean(ds,axis=0) for s,ds in pairs.items()}
    for s, gain in means.items():
        print(f'{s} pooled: gain {dy.margin(gain)}, over charged sham {dy.margin(gain-means[0])}, '
              f'over 1.4x {dy.margin(gain-np.mean(target,axis=0))}')
    return means


def collect(data, args):
    pos = challenge.positions(data)
    cache = challenge.read_cache(args.cache) if args.cache.exists() else {}
    probe = challenge.Probe(args.engine,args.net)
    try:
        with args.cache.open('a') as f:
            for i,(turns,*_) in enumerate(data.cases):
                change = first_change(turns)
                if change is None or change[1]+challenge.FEE > 4*max(dy.BUDGETS):
                    continue
                at = pos[data.keys[i]]
                for mv in change[2:]:
                    if (at,mv) not in cache:
                        trace = probe.search(at,mv)
                        print(json.dumps((at,mv,trace)),file=f,flush=True)
                        cache[at,mv] = trace
    finally:
        probe.close()
    print(len(cache),'distinct probes')


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('stage', choices=['fit','collect','test'])
    p.add_argument('train', nargs='+')
    p.add_argument('--held', nargs='+')
    p.add_argument('--cache', required=True, type=Path)
    p.add_argument('--plan', type=Path)
    p.add_argument('--engine'); p.add_argument('--net')
    a = p.parse_args()
    if a.stage == 'fit' and a.held or a.stage == 'test' and not a.held:
        p.error('only test on the held-out shard; only fit on development')
    sample = dy.Sample(a.held, dy.exclude(a.train)) if a.held else dy.Sample(a.train)
    if a.stage == 'collect':
        return collect(sample, a)
    facts = list(triggers(sample, challenge.read_cache(a.cache)))
    if a.stage == 'fit':
        scale = float(np.median([abs(f[-1]) for f in facts if f and f[-1]]))
        values = compare(sample, facts, scale, [0,0.5,1,2])
        strength = max((0.5,1,2), key=lambda s:values[s].mean())
        plan = dict(scale=scale, strength=strength, fee=challenge.FEE)
        print('selected', plan)
        a.plan.write_text(json.dumps(plan))
    else:
        plan = json.loads(a.plan.read_text())
        assert plan['fee'] == challenge.FEE
        compare(sample,facts,plan['scale'],[0,plan['strength']])


if __name__ == '__main__':
    main()
