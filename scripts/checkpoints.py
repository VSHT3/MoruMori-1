#!/usr/bin/env python3
"""One earlier stop inside an iteration, at equal average nodes.

The input positions are the self-play originals from collect_races.py and the
sample fixed in its audit.jsonl. Reproduce the move of an interruption from
actual root events. Never decide on the basis of how a *later* pass ends.
"""

import argparse
import bisect
import collections
from dataclasses import dataclass
import json
import math
import os
from pathlib import Path
import subprocess
import sys

import numpy as np

from collect_races import Engine, positions
from decision_yield import exclude, expected, margin
from race_value import valuation

BUDGETS = (80000, 100000)
END = 560000
FIRST = 15000


class Log(Engine):
    def events(self, position, cap):
        self.send('position '+position)
        self.send(f'go nodes {cap}')
        data = []
        for l in self.lines('bestmove'):
            if l.startswith('info string '):
                fields=l.split()[2:]
                if fields[0] in ('start','lead','first','complete','pass'):
                    data.append([int(x) if x.lstrip('-').isdigit() else x for x in fields])
        return l.split()[1], data


@dataclass
class Record:
    key: str
    pos: str
    band: int
    leads: list
    stops: list

    def interrupted(self,cap):
        # The check at node n precedes any score returned by that node.
        j=bisect.bisect_left(self.leads,(cap,))
        return self.leads[j-1][1]


def decode(key, pos, events):
    scores=[]
    stops=[]
    leads=[]
    eligible=False
    band=None
    factor=0
    for action,n,*args in events:
        if action=='start':
            d,leader,guess=args
            leads.append((n,leader))
            first=True
        elif action=='first':
            mv,v,lo,hi=args
            if eligible and first and mv==leader and lo<v<hi and v>=guess and abs(v)<31872:
                stops.append((n,mv,n/factor,True))
            first=False
        elif action=='lead':
            leads.append((n,args[0]))
        elif action=='pass':
            what,mv,v=args
            if what=='low':
                leads.append((n,leader))
            if eligible and d>=8 and what=='high' and mv==leader and abs(v)<31872:
                stops.append((n,mv,n/factor,False))
        elif action=='complete':
            d,mv,cp,work=args
            scores.append(expected(cp))
            spread=max(scores[-6:])-min(scores[-6:])
            factor=(1.10-work/n)*.74*math.sqrt(max(3,10*spread))
            if n>=FIRST:
                eligible=True
                if band is None:
                    band=int(abs(cp)>40)+int(abs(cp)>120)
                stops.append((n,mv,n/factor,False))
    # Collapse moves that changed at one instant without charging a node.
    leads=list(dict(leads).items())
    assert leads and leads[0][0]==0 and all(a[0]<b[0] for a,b in zip(leads,leads[1:]))
    return Record(key,pos,band,leads,stops)


def collect(a):
    done=0
    if a.trace.exists():
        with a.trace.open() as old:
            done=sum(1 for _ in old)
    os.environ['MORUMORI_CHECKPOINTS']='1'
    p=Log(a.engine)
    del os.environ['MORUMORI_CHECKPOINTS']
    ref=Engine(a.reference)
    eligible=positions([a.input/'data-fresh.jsonl'],exclude([a.input/'data-a.jsonl',a.input/'data-b.jsonl']))
    try:
        with a.audit.open() as prior, a.trace.open('a') as out:
            for i,line in enumerate(prior):
                game,key,position,_,_=json.loads(line)
                other,warm,pos=next(eligible)
                assert tuple(game)==other and position==pos
                if i<done:continue
                p.search(warm,40000)
                final,events=p.events(pos,END)
                r=decode(key,pos,events)
                assert final==r.interrupted(END),(i,final,r.interrupted(END))
                if i<32:
                    for cap in (80000,100000,320000):
                        ref.search(warm,40000)
                        played=ref.search(pos,cap,False)[0]
                        assert r.interrupted(cap)==played,(i,cap,r.interrupted(cap),played)
                print(json.dumps([key,pos,events],separators=(',',':')),file=out,flush=True)
                if (i+1)%256==0:print('logged',i+1,flush=True)
    finally:
        p.close();ref.close()


def price(records,mean,extra):
    # These are breakpoints for a common soft budget. If a stopping
    # opportunity would always be preempted by an earlier one, ignore it.
    cap=4*mean
    assert cap<=END
    old,changes,base=[],[],[]
    for i,r in enumerate(records):
        high=0
        prev=None
        for n,m,threshold,first in r.stops:
            if n>=cap:break
            if first and not extra:continue
            if threshold<=high:continue
            cur=(n,m,first)
            if prev is None:base.append(cur)
            else:changes.append((high,i,cur))
            prev,high=cur,threshold
        assert prev is not None
        changes.append((high,i,(cap,r.interrupted(cap),False)))
    old=list(base)
    budget=mean*len(old)
    paid=sum(x[0] for x in old)
    assert paid<=budget
    # Each tied price is one randomized decision for the entire band.
    from itertools import groupby
    for _,ties in groupby(sorted(changes),key=lambda x:x[0]):
        to_change=[(i,x) for _,i,x in ties]
        step=sum(x[0]-old[i][0] for i,x in to_change)
        if paid+step>budget:
            q=(budget-paid)/step
            proposed=list(old)
            for i,x in to_change: proposed[i]=x
            choices=[]
            for a,b in zip(old,proposed):
                choices.append(((a,1-q),(b,q)) if a!=b and q else ((a,1.),))
            assert abs(sum(n*w for pair in choices for (n,_,_),w in pair)-budget)<1e-4
            return choices
        for i,x in to_change:old[i]=x
        paid+=step
    raise ValueError('unreachable mean')


def simulate(records,b,extra):
    result={}
    for band in [0,1,2]:
        group=[r for r in records if r.band==band]
        result.update(zip([r.key for r in group],price(group,b,extra)))
    return result


def compare(a):
    with a.trace.open() as f:
        all_rows=[decode(*json.loads(line)) for line in f]
    assert len(all_rows)==3072 and len({r.key for r in all_rows})==3072
    rows=[r for r in all_rows if r.band is not None and r.stops[0][0]<4*min(BUDGETS)]
    policies={(b,k):simulate(rows,round(1.4*b) if k=='more' else b,k=='early')
              for b in BUDGETS for k in ('old','early','more')}
    labels={}
    if a.scores.exists():
        with a.scores.open() as f:
            for line in f:
                key,m,v=json.loads(line);labels[key,m]=v
    judge=Engine(a.reference,net=a.net)
    try:
        with a.scores.open('a') as output:
            for r in rows:
                moves={m for policy in policies.values() for (_,m,_),w in policy[r.key] if w}
                if len(moves)<2:continue
                for m in sorted(moves):
                    if (r.key,m) not in labels:
                        v=valuation(judge,r.pos,m,800000)
                        labels[r.key,m]=v
                        print(json.dumps([r.key,m,v]),file=output,flush=True)
    finally:
        judge.close()
    print(len(rows),'roots;',len(labels),'isolated 800k searches')
    gains=collections.defaultdict(list)
    for b in BUDGETS:
        v={}
        for k in ('old','early','more'):
            schedule=policies[b,k]
            v[k]=np.array([sum(w*labels.get((r.key,m),0.) for (_,m,_),w in schedule[r.key]) for r in rows])
            if k!='old':
                delta=v[k]-v['old'];gains[k].append(delta)
                count=sum(w*flag for r in rows for (_,m,flag),w in schedule[r.key])
                print(b,k,margin(delta),'new stops',round(count,1))
    for k,pairs in gains.items():print('pooled',k,margin(np.mean(pairs,axis=0)))
    effect=np.mean(gains['early'],axis=0)
    print('passes',min(t.mean() for t in gains['early'])>0 and effect.mean()>1.96*effect.std(ddof=1)/math.sqrt(len(effect)))


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for name in ['input','engine','reference','audit','net','trace','scores']:p.add_argument(name,type=Path)
    args=p.parse_args()
    collect(args)
    compare(args)
