"""judge.py ENGINE POOL KIDS OUT NODES PROCS MINUTES : each child 'id|move' searched from empty tables; OUT: child, score for the side that moved (cp), nodes"""
import sys,subprocess,threading,time,os
eng,pf,kf,outf,N,T,mins=sys.argv[1:8]; PO={}
for l in open(pf):
    a=l.rstrip('\n').split('\t'); PO[a[0]]=(a[1],int(a[2]),a[3].split())
done=set(l.split('\t')[0] for l in open(outf)) if os.path.exists(outf) else set()
K=[k for k in (l.split()[0] for l in open(kf)) if k not in done]; it=iter(K); lock=threading.Lock(); out=open(outf,'a'); end=time.time()+float(mins)*60
def work():
    e=subprocess.Popen(['nice','-n','10',eng],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1<<16)
    def say(s): e.stdin.write(s+'\n'); e.stdin.flush()
    say('setoption name Hash value '+os.environ.get('HASH','32'))
    while time.time()<end:
        with lock: k=next(it,None)
        if k is None: break
        p,m=k.split('|'); s,j=p.split('.'); f,t,mv=PO[s]; q=mv[:t+2*int(j)]+[m]
        say('ucinewgame'); say('position fen '+f+' moves '+' '.join(q)+'\ngo nodes '+N); v=None; n=0
        for l in e.stdout:
            if l.startswith('info depth') and 'bound' not in l and ' score ' in l:
                w=l.split(); i=w.index('score'); v=int(w[i+2]); n=w[w.index('nodes')+1] if 'nodes' in w else 0
                if w[i+1]=='mate': v=30000-v if v>0 else -30000-v
            elif l.startswith('bestmove'):
                if v is None:   # nothing to search: the game is over
                    import chess
                    b=chess.Board(f)
                    for u in q: b.push_uci(u)
                    v=-30000 if b.is_checkmate() else 0
                break
        with lock: out.write(f'{k}\t{-v}\t{n}\n'); out.flush()
    say('quit'); e.wait()
th=[threading.Thread(target=work) for _ in range(int(T))]; [x.start() for x in th]; [x.join() for x in th]
