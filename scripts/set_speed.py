#!/usr/bin/env python3
"""What sets of switches cost in speed, against all off, over recorded games.

    set_speed.py TUNE_ENGINE SETS

SETS holds one set a line: a name and its switches, name,name,...; the first line is
what the others are measured against, usually "none" alone. factorial.py prices a
switch in the company of others that have paid for shared machinery already, so the
sum of its prices is too low for a set: this measures the set itself. Every second
move of each third game of speed_games.txt is searched with 30,000 nodes; the bench
alone is too small, its tree differs by 2% for a rule that costs nothing. Go by the
instructions: the cycles depend on what else the machine does. Needs perf (Linux)."""
import os,re,subprocess,sys
from concurrent.futures import ThreadPoolExecutor as T
E=sys.argv[1]; G=[l.strip().split(' moves ') for l in open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'speed_games.txt')) if not l.startswith('#')][::2]
sets=[(l.split() +[''])[:2] for l in open(sys.argv[2]) if l.strip()]; sets=[(a,[x for x in b.split(',') if x]) for a,b in sets]
def part(j):
    e,on,k=j; say='setoption name Hash value 64\n'+''.join(f'setoption name {x} value 1\n' for x in on)
    p=subprocess.Popen(['perf','stat','-x,','-e','instructions:u,cycles:u',e],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,bufsize=1); p.stdin.write(say); n=0; t=0
    for fen,mv in G[k::4]:
        mv=mv.split(); p.stdin.write('ucinewgame\n')
        for i in range(k%2,len(mv),2):
            p.stdin.write(f'position fen {fen} moves {" ".join(mv[:i])}\ngo nodes 30000\n'); p.stdin.flush(); last=0
            while not (l:=p.stdout.readline()).startswith('bestmove'):
                if not l: raise SystemExit('died')
                m=re.search(r' nodes (\d+) .*?time (\d+)|time (\d+) .*? nodes (\d+)',l)
                if ' nodes ' in l: last=int(re.search(r' nodes (\d+)',l)[1])
            n+=30000 if last>25000 else last
    p.stdin.write('quit\n'); p.stdin.flush(); err=p.stderr.read(); v={k2:int(l.split(',')[0]) for l in err.split('\n') for k2 in ('instructions','cycles') if k2 in l and l[:1].isdigit()}
    return n,v.get('instructions',0),v.get('cycles',0)
jobs=[(E,on,k) for a,on in sets for k in range(4)]
with T(14) as t: r=list(t.map(part,jobs))
tot=[[sum(x) for x in zip(*r[4*i:4*i+4])] for i in range(len(sets))]; b=tot[0]
for (a,on),(n,i,c),q in zip(sets,tot,range(99)):
    d=[100*(r[4*q+k][1]/r[4*q+k][0]/(r[k][1]/r[k][0])-1) for k in range(4)]; m=sum(d)/4; e=(sum((x-m)**2 for x in d)/12)**.5
    print(f'{a:22} {len(on):3} rules  {n/1e6:.1f}M nodes  instructions {100*(i/n/(b[1]/b[0])-1):+5.1f}% (+/- {2*e:.1f})  cycles {100*(c/n/(b[2]/b[0])-1):+5.1f}%',flush=True)
