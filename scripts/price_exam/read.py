"""read.py RULES WEIGHTS KIDS[,KIDS2..] OUT.npz RUN... : all readings, per rule, with errors by stretch. For parts (rule on = part off) the sign is turned by --off."""
import sys,collections,numpy as np
off='--off' in sys.argv; N=50000; a=[x for x in sys.argv[1:] if not x.startswith('--')]; rf,wf,kf,of,*runs=a
nm=[l.split()[0] for l in open(rf) if l.strip()]; WT={l.split()[0]:float(l.split()[1]) for l in open(wf)}
wp=lambda v:100/(1+np.exp(-np.clip(v,-1500,1500)/85))
V={}
for f in kf.split(','):     # a deeper judge takes the place of the one before, position by position; children only the first has seen are moved by the mean step
    U=collections.defaultdict(dict)
    for l in open(f): b=l.split('\t'); p,m=b[0].split('|'); U[p][m]=float(wp(int(b[1])))
    for p,u in U.items():
        o=V.get(p,{}); c=[m for m in u if m in o]; t=np.mean([u[m]-o[m] for m in c]) if c else 0
        V[p]={**({m:x+t for m,x in o.items()} if c else {}),**u}
V={p+'|'+m:x for p,u in V.items() for m,x in u.items()}
best={}
for k,v in V.items(): p=k.split('|')[0]; best[p]=max(best.get(p,-1),v)
CK=[N//8,N//4,N//2,N]
P=[];X=[];Y=[];CL=[];J=[];WW=[];miss=0;tot=0
RD=['A capped price','B price','C drawn on','D score error','E sees it early','dull depth','dull same move','A at a half','A at a quarter','A at an eighth','near 1 point','A all four','calm (moves changed)','A mean of sizes']
pid={}; sid={}
for f in runs:
    for l in open(f):
        b=l.rstrip('\n').split('\t')
        if len(b)!=4 or not l.endswith('\n'): continue
        p,bits,mv,it=b; s,j=p.split('.')
        if s not in WT: continue
        I=[x.split(':') for x in it.split()]
        if not I: continue
        if int(I[-1][1])>1.02*N:   # a longer search, read as if it had been stopped here
            I=[x for x in I if int(x[1])<=N] or I[:1]; mv=I[-1][3]
        if p in best:
            bp=best[p]; h=[]
            for c in CK[:-1]:
                q=[x for x in I if int(x[1])<=c]; h.append(q[-1][3] if q else I[0][3])
            h.append(mv); v=[V.get(p+'|'+m) for m in h]; tot+=1; miss+=v[-1] is None
            L=[bp-x if x is not None else np.nan for x in v]
            good=True; e=np.log2(max(1000,int(I[-1][1])))+0.5 if not (L[-1]<=1) else None
            if e is None:
                e=np.log2(N)
                for x in reversed(I):
                    u=V.get(p+'|'+x[3]); 
                    if u is None or bp-u>1: break
                    e=np.log2(max(1000,int(x[1])))
            sc=(float(wp(int(I[-1][2])))-bp)**2
        else: L=[0,0,0,0]; e=None; sc=np.nan
        d=int(I[-1][0])+min(.99,max(0,np.log(N/max(1,int(I[-1][1])))/np.log(1.5)))
        chg=sum(I[i][3]!=I[i-1][3] for i in range(max(1,len(I)-5),len(I)))
        P.append(pid.setdefault(p,len(pid))); X.append(np.frombuffer(bits.encode(),np.uint8)-48); CL.append(sid.setdefault(s,len(sid))); J.append(int(j)); WW.append(WT[s])
        cp=[min(5,x) if x==x else np.nan for x in L]
        Y.append([-cp[3],-L[3],0,-sc,-(e if e is not None else 0),d,-float(L[3]>.0001) if L[3]==L[3] else 0,-cp[2],-cp[1],-cp[0],-float(L[3]>1) if L[3]==L[3] else -1,-cp[3],-chg,-np.nanmean(cp) if any(x==x for x in cp) else np.nan])
P=np.array(P);X=np.array(X,float);Y=np.array(Y,float);CL=np.array(CL);J=np.array(J);W=np.array(WW)
# a move without a price: the mean loss of the unjudged is not known; take the position's mean
for j in range(Y.shape[1]):
    b=np.isnan(Y[:,j])
    if b.any():
        n=np.bincount(P[~b],minlength=P.max()+1); m=np.bincount(P[~b],Y[~b,j],P.max()+1)/np.maximum(n,1); Y[b,j]=m[P[b]]
Y[:,2]=2*Y[:,0]-Y[:,8]   # two more doublings like the last two
print(len(P),'searches',len(pid),'positions',len(sid),'stretches; without a price %.4f'%(miss/max(1,tot)))
tw=sum(WT.values())
def fit(sel,cols):
    p,x,y,w,c=P[sel],X[sel],Y[np.ix_(sel,cols)],W[sel],CL[sel]; n=np.maximum(np.bincount(p,minlength=len(pid)),1)
    x=x-np.stack([np.bincount(p,x[:,k],len(pid)) for k in range(x.shape[1])],1)[p]/n[p][:,None]
    y=y-np.stack([np.bincount(p,y[:,k],len(pid)) for k in range(y.shape[1])],1)[p]/n[p][:,None]
    # every stretch counts by its weight, not by its number of runs
    w=w/n[p]; xw=x*w[:,None]; A=np.linalg.inv(x.T@xw); B=A@(xw.T@y); r=y-x@B; se=np.zeros_like(B)
    for k in range(y.shape[1]):
        g=xw*r[:,k][:,None]; U=np.stack([np.bincount(c,g[:,q],len(sid)) for q in range(x.shape[1])],1); se[:,k]=np.sqrt(np.einsum('ij,jk,ik->i',A,U.T@U,A))
    return B,se
al=np.arange(len(P)); w3=al[J>0]; h=(CL%2)==0
B,se=fit(w3,list(range(14))); B4,s4=fit(al,[0]); B[:,11]=B4[:,0]; se[:,11]=s4[:,0]
H1,_=fit(w3[h[w3]],list(range(14))); H2,_=fit(w3[~h[w3]],list(range(14)))
sg=-1 if off else 1; B*=sg; H1*=sg; H2*=sg
for k in (0,1,2,7,8,9,11,13): B[:,k]*=417; se[:,k]*=417; H1[:,k]*=417; H2[:,k]*=417
np.savez(of,B=B,se=se,H1=H1,H2=H2,nm=np.array(nm),rd=np.array(RD))
