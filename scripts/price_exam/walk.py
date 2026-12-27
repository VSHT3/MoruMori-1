"""The price of the moves that search rules choose; rejected as an exam (EXPERIMENTS.md, "An exam for search rules").
In order: stretches.py, walk.py (a cheap look, 30,000 nodes), pick.py kids, judge.py, pick.py draw, walk.py, rare.py, judge.py, read.py, against.py.
parts.txt: 20 whole parts of `bench/deep-parts`, whose values lie outside the bounds of params.rs: that build must not clamp them.

walk.py ENGINE STRETCHES OUT NODES PROCS SEED MINUTES RULES P [MAXRUNS]
Each run: one stretch (four own moves in a row, tables empty at the first), one draw of the rules; the next run of the same
stretch plays the opposite draw. RULES: lines `label name=value,name=value` (value when ON). Writes one line for each search."""
import sys,subprocess,threading,random,time,os
eng,sf,outf,N,T,seed,mins,rf,p=sys.argv[1:10]; most=int(sys.argv[10]) if len(sys.argv)>10 else 1<<60; p=float(p)
ST=[l.rstrip('\n').split('\t') for l in open(sf)]
RU=[]
for l in open(rf):
    w=l.split()
    if w: RU.append((w[0],[x.split('=') for x in (w[1].split(',') if len(w)>1 and '=' in w[1] else [w[0]+'=1'])]))
end=time.time()+float(mins)*60; nxt=0; lock=threading.Lock(); out=open(outf,'a')
def draw(k):
    r=random.Random(f'{seed}:{k//2}'); m=[r.random()<p for _ in RU]
    if k&1: m=[not x for x in m] if p==.5 else [r.random()<p for _ in RU]
    return m
def stretch(k):
    j=k//2; cy,i=divmod(j,len(ST)); o=list(range(len(ST))); random.Random(f'o{seed}:{cy}').shuffle(o); return ST[o[i]]
def work():
    global nxt
    e=subprocess.Popen(['nice','-n','10',eng],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1<<16)
    def say(s): e.stdin.write(s+'\n'); e.stdin.flush()
    say('uci'); D={}
    for l in e.stdout:
        w=l.split()
        if l.startswith('option name') and 'default' in l and 'spin' in l: D[w[2]]=w[w.index('default')+1]
        if l.startswith('uciok'): break
    say('setoption name Hash value 32')
    while time.time()<end:
        with lock: k=nxt; nxt+=1
        if k>=most: break
        m=draw(k); sid,fen,t,mv=stretch(k); mv=mv.split(); t=int(t); buf=[]
        o=[]
        for (lab,sets),x in zip(RU,m):
            for a,v in sets: o.append(f'setoption name {a} value {v if x else D[a]}')
        say('ucinewgame'); say('\n'.join(o)); bits=''.join('01'[x] for x in m)
        for j in range(4):
            q=mv[:t+2*j]; say('position fen '+fen+(' moves '+' '.join(q) if q else '')+'\ngo nodes '+N); r=[]
            for l in e.stdout:
                if l.startswith('info depth') and 'bound' not in l and ' pv ' in l:
                    w=l.split(); s=w.index('score'); v=int(w[s+2])
                    if w[s+1]=='mate': v=30000-v if v>0 else -30000-v
                    r.append((w[2],w[w.index('nodes')+1],v,w[w.index('pv')+1]))
                elif l.startswith('bestmove'): b=l.split()[1]; break
            else: raise RuntimeError('engine ended')
            buf.append(f'{sid}.{j}\t{bits}\t{b}\t'+' '.join(f'{d}:{n}:{v}:{u}' for d,n,v,u in r)+'\n')
        with lock: out.writelines(buf); out.flush()
    say('quit'); e.wait()
th=[threading.Thread(target=work) for _ in range(int(T))]; [x.start() for x in th]; [x.join() for x in th]
