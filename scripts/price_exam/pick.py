"""pick.py kids OUT PILOT... : children of positions where the pilot differs.   pick.py draw KIDS COUNT SEED OUT PILOT... : stretches by stake."""
import sys,collections,random,math
def load(fs):
    M=collections.defaultdict(collections.Counter)
    for f in fs:
        for l in open(f):
            a=l.split('\t')
            if len(a)==4: M[a[0]][a[2]]+=1; it=a[3].split(); 
            if len(a)==4 and len(it)>1: M[a[0]][it[-2].split(':')[3].strip()]+=0.5
    return M
if sys.argv[1]=='kids':
    M=load(sys.argv[3:]); n=0
    with open(sys.argv[2],'w') as h:
        for p,c in M.items():
            if len(c)>1:
                for m in c: h.write(f'{p}|{m}\n'); n+=1
    print(len(M),'positions',sum(len(c)>1 for c in M.values()),'contested',n,'children')
else:
    V={}
    for l in open(sys.argv[2]): a=l.split('\t'); V[a[0]]=100/(1+math.exp(-max(-1500,min(1500,int(a[1])))/85))
    M=load(sys.argv[6:]); S=collections.defaultdict(float); st=set()
    for p,c in M.items():
        s=p.split('.')[0]; st.add(s)
        if len(c)<2: continue
        v={m:V[p+'|'+m] for m in c if p+'|'+m in V}
        if len(v)<2: continue
        b=max(v.values()); L={m:min(5,b-x) for m,x in v.items()}; n=sum(c[m] for m in L)+1; mu=sum(c[m]*L[m] for m in L)/n   # one more vote for the best
        S[s]+=(sum(c[m]*L[m]**2 for m in L)/n-mu*mu)*(0.5 if p.endswith('.0') else 1)
    st=sorted(st); q={s:math.sqrt(S[s]) for s in st}; mean=sum(q.values())/len(q); q={s:x+0.25*mean for s,x in q.items()}; T=sum(q.values()); n=int(sys.argv[3])
    # systematic draw: every stretch at most once, weight 1 / chance
    r=random.Random(int(sys.argv[4])); r.shuffle(st); pr={s:n*q[s]/T for s in st}
    for _ in range(30):
        big=[s for s in st if pr[s]>=1]; rest=[s for s in st if pr[s]<1]; k=(n-len(big))/max(1e-9,sum(q[s] for s in rest)); pr={s:(1 if s in set(big) else k*q[s]) for s in st}
    u=r.random(); c=0; W=[]
    for s in st:
        if int(c+pr[s]+u)>int(c+u): W.append((s,1/pr[s]))
        c+=pr[s]
    open(sys.argv[5],'w').writelines(f'{s} {w:.4f}\n' for s,w in W); tot=len(st)
    print(len(W),'stretches of',tot,'; sum of weights %.0f; certain %d; stake kept: noise at equal searches x%.2f of an even draw'%(sum(w for _,w in W),sum(pr[s]>=1 for s in st),sum(q.values())/len(q)/math.sqrt(sum(x*x for x in q.values())/len(q))))
