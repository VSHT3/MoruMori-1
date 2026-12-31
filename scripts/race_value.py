#!/usr/bin/env python3
"""What does continuing a search buy the move? Replay, no games or new labels in the player.

    race_value.py fit  development.jsonl DEV --engine P --net HELPER --plan choices.json
    race_value.py test audit.jsonl AUDIT --engine P --net HELPER --plan choices.json --train development.jsonl --training-values DEV

Both inputs come from collect_races.py. The chooser never sees the independent judge.
Each live price is an index: the harder time is to buy, the higher the index required
to continue. We replay the whole chain of decisions. Only the original search may
supply a move, including after a disagreement. A search that cannot complete a round
has paid its nodes but does not get its answer. An equal number of nodes is assigned
in each initial score band. This measures stopping, not game strength or clock safety.
"""

import argparse
import collections
from dataclasses import dataclass
import hashlib
import json
import math
from pathlib import Path

import numpy as np
from sklearn.ensemble import HistGradientBoostingRegressor

from collect_races import END, Engine
from decision_yield import FIRST, board_id, expected, margin

BUDGETS = (80_000, 100_000)
TRAIN_NODES = 200_000
JUDGE_NODES = 800_000
BASE_FEATURES = 13


def observations(turns):
    """Use bounds as evidence about disputes, never as exact sibling scores."""
    previous, seen, first, held, history = {}, None, 0, 0, []
    old_line = []
    unique = set()
    for depth, n, cp, best, own, paid, passes, _, line, choices in turns:
        val = expected(cp)
        history.append(val)
        spread = max(history[-6:])-min(history[-6:])
        share = own/n
        target = (1.10-share)*0.74*math.sqrt(max(3,10*spread))
        if best != seen:
            first,held,seen = n-paid,0,best
        held += 1
        unique.add(best)
        # For an old feature control, don't read rival scores, the PV or replies.
        base = [math.log(n), math.log(target), share, spread, abs(val-50), val-50,
                math.log(paid), depth, held, len(unique), first/n, passes, len(choices)]
        assert len(base) == BASE_FEATURES
        info = {m[0]:m for m in choices}
        win = info[best]
        loss = [m for m in choices if m[0] != best]
        common = 0
        for x,y in zip(old_line,line):
            if x != y:
                break
            common += 1
        if n >= FIRST and loss:
            runner = max(loss,key=lambda x:x[10])
            closest = max(loss,key=lambda x:(x[1],x[2]))
            busy = max(loss,key=lambda x:x[2])
            # Score distances in centipawns and in expected score. An upper
            # bound two points below the best is different if the opponent
            # needed almost all the work for one reply or had plenty to spare.
            def facts(m):
                name,v,cost,bar,d,hist,reply,used,other,total,all_cost = m
                old = previous.get(name)
                return [min(cp-v,500),val-expected(v),v > bar,depth-d,math.log(cost),cost/paid,
                        all_cost/n,hist,used/max(1,total),total/cost,other == -32001,
                        min(500,-v-other),bool(old and reply != old[6]),
                        0 if not old else v-old[1],0 if not old else math.log(cost/old[2])]
            # Every such witness is a real reply. A missing reply or an
            # unchanged cached one is never evidence for a new refutation.
            other_cost = sum(m[2] for m in loss)
            pressure = [0.0]*6
            for name,v,cost,bar,d,_,reply,*_ in loss:
                old = previous.get(name)
                tight = v >= min(cp,bar)-6
                changes = bool(old and old[6] and reply and old[6]!=reply)
                if tight:
                    pressure[0] += 1
                    pressure[1] += cost
                if changes:
                    pressure[2] += cost
                    if tight:
                        pressure[3] += cost
                if d+1 >= depth:
                    pressure[4] += cost
                pressure[5] += cost*cost
            rich = [common, common/max(1,len(line)), len(line), runner is closest,
                    runner is busy, closest is busy, other_cost/paid,
                    sum(m[2] for m in choices)/paid, pressure[0]/len(loss),
                    *[x/other_cost for x in pressure[1:5]],pressure[5]/other_cost**2,
                    *facts(win), *facts(closest), *facts(busy), *facts(runner)]
            yield n, best, cp, base+rich
        previous,old_line = info,line


@dataclass
class Case:
    source: tuple
    identity: str
    position: str
    last: str
    work: np.ndarray
    moves: list
    features: np.ndarray
    band: int


def load(path):
    cases = []
    with open(path) as f:
        for row in f:
            game,key,position,final,turns = json.loads(row)
            assert game[0].endswith('.bin')
            seq = list(observations(turns))
            if not seq:
                continue
            n,m,cp,features = zip(*seq)
            # Never grant a move from a search past the smallest hard cap.
            if n[0] > 4*min(BUDGETS):
                continue
            assert all(y>x for x,y in zip(n,n[1:])) and n[-1]<=END
            cases.append(Case(tuple(game),key,position,final,np.array(n),list(m),np.array(features),
                              int(abs(cp[0])>40)+int(abs(cp[0])>120)))
    assert len({c.identity for c in cases}) == len(cases)
    assert len({board_id(c.position) for c in cases}) == len(cases)
    return cases


def independent(fit, audit):
    assert not {c.source for c in fit}.intersection(c.source for c in audit)
    assert not {board_id(c.position) for c in fit}.intersection(board_id(c.position) for c in audit)


def valuation(engine, pos, m, nodes):
    move, answers, _ = engine.search(pos+' '+m, nodes)
    if move in ('0000','(none)'):
        if not answers or abs(answers[-1][2])<30000:
            return 50.0
        return 100.0
    assert answers
    # Scores are from the side that replies. Convert before averaging.
    return float(np.mean([expected(-row[2]) for row in answers[-2:]]))


def judged(path, nodes, questions, engine, net):
    scores = {}
    if path.exists():
        with path.open() as old:
            for row in old:
                key,m,at,score=json.loads(row)
                assert at==nodes and (key,m) not in scores
                scores[key,m]=score
    worker = None
    try:
        with path.open('a') as f:
            for case,moves in questions:
                if len(moves)<2:
                    continue
                for m in sorted(moves):
                    if (case.identity,m) in scores:
                        continue
                    if worker is None:
                        worker = Engine(engine,net=net)
                    v=valuation(worker,case.position,m,nodes)
                    scores[case.identity,m]=v
                    print(json.dumps([case.identity,m,nodes,v]),file=f,flush=True)
                    if len(scores)%256==0:
                        print('scored',len(scores),flush=True)
    finally:
        if worker:
            worker.close()
    print(len(scores),'post-move scores',nodes,'nodes each')
    return scores


class Pool:
    """A budget buys successive rounds, each priced before starting it."""
    def __init__(self,cases):
        self.cases = cases
        self.x = np.vstack([c.features for c in cases])
        self.base = self.x[:,1]-self.x[:,0]
        self.band = np.array([c.band for c in cases])
        self.owner = np.repeat(np.arange(len(cases)),[len(c.work) for c in cases])
        self.begins = np.cumsum([0]+[len(c.work) for c in cases[:-1]])
        self.rank = np.arange(len(self.x))-self.begins[self.owner]
        self.work = np.concatenate([c.work for c in cases])
        self.end = np.concatenate([np.append(c.work[1:],END) for c in cases])
        self.moves = np.array([m for c in cases for m in c.moves])
        self.final = np.array([c.last for c in cases])
        self.shape = (len(cases),self.rank.max()+1)

    def allocate(self,index,mean):
        # One blind market-clearing price for each score band. A whole
        # contiguous group tied at a price is randomized together. Its
        # expected cost and expected utility are exact, not Monte Carlo.
        cap=4*mean
        assert cap<=END
        grid = np.full(self.shape,-np.inf)
        grid[self.owner,self.rank]=index
        ceiling = np.minimum.accumulate(grid,axis=1)[self.owner,self.rank]
        widths = np.minimum(cap,self.end)-np.minimum(cap,self.work)
        admit = np.zeros(len(self.x))
        for band in np.unique(self.band):
            which = self.band==band
            selected = (self.band[self.owner]==band)&(widths>0)
            w = widths[selected]
            offers = ceiling[selected]
            left = int(mean*which.sum()-self.work[self.begins[which]].sum())
            assert 0<left<=w.sum()
            order = np.argsort(-offers)
            pivot = offers[order[w[order].cumsum().searchsorted(left)]]
            full,maybe = offers>pivot, offers==pivot
            chance = (left-w[full].sum())/w[maybe].sum()
            admit[selected] = full + chance*maybe
        work = self.work[self.begins]+np.bincount(self.owner,weights=admit*widths)
        for k in np.unique(self.band):
            assert abs(work[self.band==k].mean()-mean)<1e-6
        # A paid, interrupted iteration cannot supply a new move.
        next_ok = (self.end<=cap)&(self.end<END)
        step = admit*next_ok
        decisions = np.roll(step,1)
        decisions[self.begins]=1
        decisions -= step
        assert decisions.min()>=0 and np.allclose(np.bincount(self.owner,weights=decisions),1)
        return decisions

    def worth(self,choice,values):
        return np.bincount(self.owner,weights=choice*values)

    def questions(self,policies):
        active = np.logical_or.reduce([x>0 for x in policies])
        sets = [set() for _ in self.cases]
        for i,m in zip(self.owner[active],self.moves[active]):
            sets[i].add(str(m))
        return list(zip(self.cases,sets))

    def values(self,scores):
        return np.array([scores.get((self.cases[i].identity,m),0.) for i,m in zip(self.owner,self.moves)])

    def labels(self,scores):
        y = []
        for c in self.cases:
            v = np.array([scores.get((c.identity,m),0.) for m in c.moves])
            final = scores.get((c.identity,c.last),0.)
            for j,(n,m) in enumerate(zip(c.work,c.moves)):
                # Ask for up to another searchful, or one complete round
                # if longer. Charge the real work, not the depth reached.
                k = max(j+1,c.work.searchsorted(n*2,side='right')-1)
                if k<len(v):
                    gain,expense = v[k]-v[j], (c.work[k]-n)/n
                else:
                    gain,expense = final-v[j], (END-n)/n
                y.append([m!=c.last,final-v[j],gain,expense])
        return np.array(y)


def models(x,y,query):
    def estimate(target):
        model=HistGradientBoostingRegressor(loss='poisson',max_iter=70,learning_rate=.07,max_leaf_nodes=9,
                                          l2_regularization=4,min_samples_leaf=140,early_stopping=False,random_state=0)
        return model.fit(x,target).predict(query)
    switch,loss,block,cost = y.T
    now = query[:,0]
    upside = estimate(loss.clip(0,10))
    signed = upside-estimate((-loss).clip(0,10))
    net = estimate(block.clip(0,10))-estimate((-block).clip(0,10))
    return {'switch':np.log(estimate(switch).clip(.001,1))-now,
            'repair':np.log(upside.clip(.01))-now,
            'signed':np.log(signed.clip(.01))-now,
            'return':np.log(net.clip(.01))-np.log(estimate(cost.clip(.05,5)))-now}


def predict(train,y,query,rich,cross):
    columns = train.x.shape[1] if rich else BASE_FEATURES
    admit = train.work < END//2
    if not cross:
        return models(train.x[admit,:columns],y[admit],query.x[:,:columns])
    folds = np.array([int(c.identity[:8],16)%4 for c in train.cases])[train.owner]
    result = {}
    for k in range(4):
        use, ask = (folds!=k)&admit,folds==k
        out=models(train.x[use,:columns],y[use],train.x[ask,:columns])
        for name,value in out.items():
            result.setdefault(name,np.empty(len(folds)))[ask]=value
    return result


def mix(base, learned, weight):
    return (1-weight)*base+weight*learned


def select(data,y,values,rich):
    predictions=predict(data,y,data,rich,True)
    controls=[data.worth(data.allocate(data.base,b),values) for b in BUDGETS]
    choices=[]
    for name,pred in predictions.items():
        for weight in (.35,.7,1.):
            rule=mix(data.base,pred,weight)
            gains=[data.worth(data.allocate(rule,b),values)-old for b,old in zip(BUDGETS,controls)]
            gain=np.mean(gains,axis=0)
            print('rival' if rich else 'ordinary',name,weight,margin(gain))
            choices.append((gain.mean(),name,weight))
    _,method,weight=max(choices)
    return [method,weight]


def evaluate(pool,indices,values):
    rows=collections.defaultdict(list)
    for b in BUDGETS:
        old = indices[b,'base']
        for name in ['more','ordinary','rival']:
            change = indices[b,name]-old
            gain = pool.worth(change,values)
            agreement = pool.worth(change,pool.moves==pool.final[pool.owner])
            print(b,name,margin(gain),'agreement change',margin(100*agreement),flush=True)
            rows[name].append(gain)
    paired = {k:np.mean(v,axis=0) for k,v in rows.items()}
    for name,v in paired.items():
        print('pooled',name,margin(v))
    print('rival minus ordinary',margin(paired['rival']-paired['ordinary']))
    print('rival minus 1.4x',margin(paired['rival']-paired['more']))
    passed = (min(v.mean() for v in rows['rival'])>0 and
              paired['rival'].mean()>1.96*paired['rival'].std(ddof=1)/math.sqrt(len(pool.cases)))
    print('decision', 'worth a real clock' if passed else 'reject offline', '1.4x target',paired['rival'].mean()>=paired['more'].mean())


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('stage',choices=['fit','test'])
    p.add_argument('sample',type=Path)
    p.add_argument('labels',type=Path)
    p.add_argument('--train',type=Path)
    p.add_argument('--training-values',type=Path)
    p.add_argument('--plan',type=Path,required=True)
    p.add_argument('--engine',required=True)
    p.add_argument('--net',required=True)
    a=p.parse_args()
    def digest(path):
        with open(path,'rb') as f:
            return hashlib.file_digest(f,'sha256').hexdigest()
    if a.stage=='fit':
        cases=load(a.sample)
        data=Pool(cases)
        targets=[(c,set(c.moves)|{c.last}) for c in cases]
        print('development',len(cases),'per-move searches',sum(len(m) for _,m in targets if len(m)>1))
        scores=judged(a.labels,TRAIN_NODES,targets,a.engine,a.net)
        values,y=data.values(scores),data.labels(scores)
        plan={name:select(data,y,values,name=='rival') for name in ['ordinary','rival']}
        plan['source']=digest(a.sample),digest(a.labels),digest(a.net),digest(a.engine)
        print('frozen',plan)
        with a.plan.open('x') as out:
            json.dump(plan,out)
    else:
        plan=json.loads(a.plan.read_text())
        assert plan['source']==[digest(path) for path in (a.train,a.training_values,a.net,a.engine)]
        training=load(a.train)
        testing=load(a.sample)
        independent(training,testing)
        print('held',len(testing),'independent positions')
        train=Pool(training)
        scores=judged(a.training_values,TRAIN_NODES,[],None,None)
        y=train.labels(scores)
        pool=Pool(testing)
        indices={}
        for b in BUDGETS:
            indices[b,'base']=pool.allocate(pool.base,b)
            indices[b,'more']=pool.allocate(pool.base,round(1.4*b))
        for name in ('ordinary','rival'):
            method,weight=plan[name]
            prediction=predict(train,y,pool,name=='rival',False)[method]
            for b in BUDGETS:
                indices[b,name]=pool.allocate(mix(pool.base,prediction,weight),b)
        questions=pool.questions(indices.values())
        print('positions with disagreement',sum(len(m)>1 for _,m in questions),
              'probes',sum(len(m) for _,m in questions if len(m)>1))
        audit=judged(a.labels,JUDGE_NODES,questions,a.engine,a.net)
        evaluate(pool,indices,pool.values(audit))


if __name__=='__main__':
    main()
