#!/usr/bin/env python3
"""Reserve one paid, two-sided challenge at the end of an ordinary search.

This lab replays completed choices, NOT elapsed time and NOT a chess match. A contender
has to have led in a finished iteration; the most recent different leader qualifies.
Both alternatives are searched from the opponent's side by an isolated second opinion.
The feature path cannot see a future iteration or the 800k-node judge. The work grid
charges for both probes exactly once, including when we keep the original choice.
"""

import argparse
import copy
import json
import math
import os
import subprocess
from pathlib import Path

import numpy as np
import decision_yield as dy

PROBE = 8192
# Price each probe at 1.5x for the two fresh tables, overhead and an
# interrupted call. The replay is still not a substitute for a game clock.
FEE = 3 * PROBE


def candidates(data):
    previous = np.zeros_like(data.work, dtype=int)
    valid = np.zeros_like(data.work, dtype=bool)
    for i, (turns, _, _, _) in enumerate(data.cases):
        last = None
        for j, (_, move, *_) in enumerate(turns):
            if j and move != turns[j-1][1]:
                last = j-1
            if last is not None:
                previous[i,j] = last
                valid[i,j] = True
        if last is not None:
            valid[i,len(turns):] = True
            previous[i,len(turns):] = last
    return previous, valid


def book(data):
    """The paid path: accepted iterates must fit together with the challenge."""
    previous, valid = candidates(data)
    paid = copy.copy(data)
    paid.work = data.work + FEE * valid
    earlier = np.take_along_axis(data.gap,previous,axis=1)
    gain = np.where(valid,data.gap-earlier,0.0)
    return paid,previous,valid,gain


def replay(data, flip):
    paid,previous,valid,gain=book(data)
    change = flip & valid
    paid.gap = data.gap - change * gain
    paid.diff = np.where(change,np.take_along_axis(data.diff,previous,axis=1),data.diff)
    return [paid.schedule(paid.base,b) for b in dy.BUDGETS]


def transfer(data, plan):
    base, target, controls = [], [], []
    for b in dy.BUDGETS:
        v = data.schedule(data.base,b)
        base.append(v)
        target.append(v[:,1]-data.schedule(data.base,int(1.4*b))[:,1])
    for name, flip in plan.items():
        values = replay(data,flip)
        pairs = []
        for b,v,y,ref in zip(dy.BUDGETS,base,values,target):
            np.testing.assert_allclose(y[:,0].mean(),b)
            delta = v[:,1]-y[:,1]
            print(f'{name} {b}: score gain {dy.margin(delta)} vs 1.4x gain {dy.margin(ref)}; agreement change {100*(v[:,2]-y[:,2]).mean():+.3f}; mean {y[:,0].mean():.1f}')
            pairs.append(delta)
        both = np.mean(pairs,axis=0)
        print(f'{name} pooled {dy.margin(both)}, vs 1.4x {dy.margin(both-np.mean(target,axis=0))}')
        controls.append(both)
    print('1.4x control pooled',dy.margin(np.mean(target,axis=0)))
    return controls


def positions(data):
    wanted = set(data.keys)
    found = {}
    for r in dy.records(data.files):
        key = r['src'], r['game']
        if key in wanted:
            if key in found and found[key] != r['at']:
                raise ValueError('ambiguous game in probe source')
            found[key] = r['at']
    return found


def required(data):
    """Offline cache of possible questions. No access to their answers here."""
    pos = positions(data)
    for i,(turns,_,_,_) in enumerate(data.cases):
        eligible = {move for n,move,*_ in turns if n + FEE <= 4*max(dy.BUDGETS)}
        if len(eligible)>1:
            for m in sorted(eligible):
                yield pos[data.keys[i]],m


class Probe:
    def __init__(self, path, net):
        self.engine=subprocess.Popen([str(Path(path).resolve())],stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                                     text=True,bufsize=1,env=dict(os.environ,MORUMORI_NET=str(Path(net).resolve())))
        self.send('setoption name Hash value 1')

    def send(self,s):print(s,file=self.engine.stdin,flush=True)

    def search(self,position,m):
        self.send('ucinewgame')
        self.send('position '+position+(' ' if ' moves ' in position else ' moves ')+m)
        self.send(f'go nodes {PROBE}')
        record=[]
        for line in self.engine.stdout:
            if line.startswith('bestmove'):
                if line.split()[1] in ('0000','(none)'):
                    return []
                if not record:
                    raise RuntimeError(f'no completed search: {position} {m}')
                return record[-3:]
            if line.startswith('info string') and 'MB in large pages' not in line:
                raise RuntimeError(line.strip())
            if line.startswith('info depth ') and 'bound ' not in line:
                fields=line.split()
                k=fields.index('score');v=-int(fields[k+2])
                if fields[k+1]=='mate':v=32000 if v>0 else -32000
                if fields[2] != '0':
                    record.append((int(fields[2]),int(fields[fields.index('nodes')+1]),v))
        raise RuntimeError('probe quit')

    def close(self):
        self.send('quit')
        assert self.engine.wait(10)==0


def read_cache(file):
    with open(file) as s:
        return {(pos,m):v for pos,m,v in map(json.loads,s)}


def collect(data, args):
    cache = read_cache(args.cache) if args.cache.exists() else {}
    p=Probe(args.engine,args.net)
    try:
        with args.cache.open('a') as out:
            for pos,m in required(data):
                if (pos,m) in cache:continue
                v=p.search(pos,m)
                print(json.dumps((pos,m,v)),file=out,flush=True)
                cache[pos,m]=v
    finally:
        p.close()
    print(len(cache),'distinct post-move investigations')


def evidence(data,cache):
    # Difference in favour of the challenger. The new and old moves have
    # exactly the same probe budget and the same empty tables.
    pos=positions(data)
    _,prev,valid,_=book(data)
    edge=np.full_like(data.gap,-np.inf)
    for i,j in zip(*np.where(valid & (data.work+FEE <= 4*max(dy.BUDGETS)))):
        turns=data.cases[i][0]
        k=prev[i,j]
        _,current,_,cp=turns[j]
        _,old,_,before=turns[k]
        a = cache[pos[data.keys[i]],current]
        b = cache[pos[data.keys[i]],old]
        if not a or not b or max(abs(cp),abs(before)) >= 30000:
            continue
        last=b[-1][2]-a[-1][2]
        avg=lambda moves: sum(x[2] for x in moves[-2:])/min(2,len(moves))
        edge[i,j]=min(last,avg(b)-avg(a))
    return edge


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('stage',choices=['room','collect','select','test'])
    p.add_argument('train',nargs='+')
    p.add_argument('--held',nargs='+')
    p.add_argument('--engine');p.add_argument('--net')
    p.add_argument('--cache',type=Path);p.add_argument('--plan',type=Path)
    a=p.parse_args()
    if a.held:
        data=dy.Sample(a.held,dy.exclude(a.train))
    else:
        data=dy.Sample(a.train)
    print('independent positions',len(data.keys))
    if a.stage=='collect':
        collect(data,a)
        return
    if a.stage=='room':
        if a.held:p.error('use the development split only for the ceiling')
        _,_,_,gain=book(data)
        transfer(data,{'fee only':np.zeros_like(gain,bool),'knows both':gain>0})
        print('distinct probes required:',sum(1 for _ in required(data)))
        return
    edge=evidence(data,read_cache(a.cache))
    if a.stage=='select':
        if a.held:p.error('never select on the held data')
        # Only a recent leader is eligible. Require positive counterevidence
        # in both the last search and the mean of the last two searches.
        plans={str(c):edge>c for c in (0,10,20,40,80)}
        gains=transfer(data,plans)
        choice=list(plans)[int(np.argmax([g.mean() for g in gains]))]
        a.plan.write_text(json.dumps({'min_cp':int(choice),'per_move':PROBE,'charged':FEE}))
        print('threshold',choice)
    else:
        if not a.held:p.error('use a separate evaluation shard')
        plan=json.loads(a.plan.read_text())
        assert (plan['per_move'],plan['charged'])==(PROBE,FEE)
        transfer(data,{'fee only':np.zeros_like(edge,bool),'challenge':edge>plan['min_cp']})

if __name__=='__main__':
    main()
