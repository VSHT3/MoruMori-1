#!/usr/bin/env python3
"""Predict the challenger, not the current winner. Use only a prefix per root.

Input: collect_races.py logs. In training every move that replaces the leader
by the last search is a positive, all other rivals are negatives. No labelling
by a bound from the search in progress. Ties take the original move order.
"""

import argparse
import collections
from dataclasses import dataclass
import json
import math

import numpy as np
from sklearn.ensemble import HistGradientBoostingClassifier

from decision_yield import board_id, margin

COSTS = (80000, 100000)


@dataclass
class Race:
    key: str
    budget: int
    alternatives: list
    features: list
    current: str
    best: str


def prefix(turns, limit):
    seen = collections.defaultdict(list)
    leaders = collections.Counter()
    for depth, used, score, first, own, spent, passes, _, pv, trials in turns:
        leader = next(r for r in trials if r[0] == first)
        candidates, features = [], []
        if used >= limit:
            for i,(mv,v,n,alpha,d,h,reply,work,other,total,all_work) in enumerate(trials):
                if mv == first:
                    continue
                prev = seen[mv][-4:]
                cap = max(1, used - own)
                data = [all_work, all_work/cap, n, n/spent, n/all_work, i, depth-d,
                        h, min(score-v,1000), v>alpha, v==alpha, min(score-alpha,1000),
                        work/max(1,total), total/n, min(500,-v-other), bool(reply),
                        h-leader[5], leader[4]-d, n/max(1,leader[2]), leaders[mv],
                        depth, passes, len(trials), abs(score), own/used, leaders[first]]
                for j in (1,2,4):
                    if len(prev)<j:
                        data += [0]*8
                    else:
                        then = prev[-j]
                        data += [1,then[0],then[1],then[2],reply==then[3],
                                 then[4]-d,then[5]-h,math.log(n/then[1])]
                features.append(data)
                candidates.append(mv)
            if not candidates:
                return None
            return candidates, features, first
        leaders[first]+=1
        for mv,v,n,alpha,d,h,reply,work,other,total,all_work in trials:
            seen[mv].append((min(score-v,1000),n,all_work,reply,d,h))
    return None


def load(path, training=False, block=()):
    rows = []
    keys=set(block)
    with open(path) as f:
        for line in f:
            game,key,position,final,turns=json.loads(line)
            root=board_id(position)
            assert key not in keys and root not in keys and game[0].endswith('.bin')
            keys.update([key,root])
            for budget in ((20000,40000,80000,100000,160000) if training else COSTS):
                row=prefix(turns,budget)
                if row is not None:
                    rows.append(Race(key,budget,*row,final))
    return rows,keys


def fit(races):
    x=np.asarray([a for r in races for a in r.features],np.float32)
    y=np.asarray([m==r.best for r in races for m in r.alternatives])
    print('training',len(x),'rivals,',y.sum(),'replacements')
    model=HistGradientBoostingClassifier(max_leaf_nodes=9,max_iter=90,learning_rate=.08,
                                         min_samples_leaf=80,l2_regularization=2,early_stopping=False,random_state=0)
    return model.fit(x,y)


def read(model,races):
    x=np.asarray([a for r in races for a in r.features],np.float32)
    pred=model.predict_proba(x)[:,1]
    offsets=np.cumsum([0]+[len(r.features) for r in races])
    by=collections.defaultdict(list)
    for i,r in enumerate(races):
        if r.best==r.current:
            continue
        start,end=offsets[i:i+2]
        # If a replacement did not occur in the final narrow pass, no
        # predictor gets a free success and it stays in the denominator.
        win = np.asarray([m==r.best for m in r.alternatives])
        rank = np.argsort(-pred[start:end],kind='stable')
        base = np.argsort(-x[start:end,0],kind='stable')
        by[r.key].append([r.budget, win[base[0]],win[rank[0]],win[base[:3]].any(),win[rank[:3]].any(),win.any()])
    print('independent positions with at least one change',len(by))
    for b in COSTS:
        a=np.array([row[1:] for events in by.values() for row in events if row[0]==b],float)
        print(b,len(a),'changes, top1 / top3 (work, fitted) and coverage',100*a.mean(0))
    diffs=np.array([sum(int(r[2])-int(r[1]) for r in rows) for rows in by.values()])
    counts=np.array([len(rows) for rows in by.values()])
    rate=diffs.sum()/counts.sum()
    error=1.96*np.std(diffs-rate*counts,ddof=1)*np.sqrt(len(diffs))/counts.sum()
    print('pooled top-one advantage by position %.2f +/- %.2f percentage points'%(100*rate,100*error))
    print('decision:', 'advance to an ordering test' if rate>=.10 and rate>error else 'reject')


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('development');p.add_argument('audit')
    a=p.parse_args()
    train,keys=load(a.development,True)
    model=fit(train)
    del train
    audit,_=load(a.audit,block=keys)
    read(model,audit)


if __name__=='__main__':
    main()
