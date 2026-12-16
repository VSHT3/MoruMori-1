import numpy as np,netio,time
N=netio.net();hd,h=netio.tree('lab_data/dense.bin');fens=open('lab_data/dense.bin.fen').read().split('\n')
ROOT,SEQ,STM,PLY,PCS,RAW,THR,DEP=range(8)
b=np.minimum((hd[:,PCS]-2)//4,7);K=400/(255*255*N['qb'])
PI={c:i for i,c in enumerate("PNBRQKpnbrqk")}
def psq(i):
    o=[];sq=56
    for c in fens[i].split(' ')[0]:
        if c=='/':sq-=16
        elif c.isdigit():sq+=int(c)
        else:o.append(PI[c]*64+sq);sq+=1
    return o
def contrib(idx):
    x=h[idx].astype(np.float32);x*=x;W=N['ow'][b[idx]].astype(np.float32);s=hd[idx,STM]
    return x,np.where(s[:,None]==0,W,np.roll(W,-768,1))*K
def ridge(X,y,l):
    A=X.T@X;A[np.diag_indices_from(A)]+=l*np.trace(A)/len(A);return np.linalg.solve(A,X.T@y)
stat=lambda e:np.array([np.sqrt((e**2).mean()),np.median(abs(e)),np.percentile(abs(e),90)])
R={}
def add(k,e,o):R.setdefault(k,[]).append(stat(e[o]))
for r in range(hd[:,ROOT].max()+1):
    I=np.where(hd[:,ROOT]==r)[0];n=len(I)
    if n<5000: continue
    c=I[:n//5][-8000:];te=I[n//5:][::4]
    xc,wc=contrib(c);xt,wt=contrib(te);full=lambda x,w:(x*w).sum(1)
    Ec,Et=full(xc,wc),full(xt,wt);ok=abs(hd[te,RAW])<600;okc=abs(hd[c,RAW])<1200
    sc=1-2*hd[c,STM].astype(np.float32);st=1-2*hd[te,STM].astype(np.float32)
    P=np.zeros((len(c)+len(te),768),np.float32)
    for j,i in enumerate(np.concatenate([c,te])): P[j,psq(i)]=1
    Pc,Pt=P[:len(c)],P[len(c):]
    mp=Pc.mean(0);m=xc.mean(0);v=(xc*wc).var(0)
    for k in (64,96,128,192,256,384):
        keep=np.zeros(1536,bool)
        for p in (0,768): keep[p+np.argsort(-v[p:p+768])[:k]]=True
        f=lambda x,w:(x[:,keep]*w[:,keep]).sum(1)+(m[~keep]*w[:,~keep]).sum(1)
        rc,rt=Ec-f(xc,wc),Et-f(xt,wt);add((k,'0 frozen'),rt,ok)
        # white-minus-black residual is close to odd in side to move: features times +-1 plus both intercepts
        A=lambda x,s,Q:np.concatenate([(x[:,keep]/65025-m[keep]/65025)*s[:,None],s[:,None],np.ones((len(s),1),np.float32)]+([(Q-mp)*s[:,None]] if Q is not None else []),1)
        for nm,Qc,Qt in (('1 refit',None,None),('2 refit+psqt',Pc,Pt)):
            t0=time.time();w=ridge(A(xc,sc,Qc)[okc],rc[okc],3e-4);add((k,nm),rt-A(xt,st,Qt)@w,ok)
    # psqt alone
    B=lambda Q,s:np.concatenate([(Q-mp)*s[:,None],s[:,None],np.ones((len(s),1),np.float32)],1)
    w=ridge(B(Pc,sc)[okc],Ec[okc],3e-4);add((0,'psqt only'),Et-B(Pt,st)@w,ok)
for k in sorted(R): print(k,'rms %.1f median %.1f p90 %.1f'%tuple(np.mean(R[k],0)),len(R[k]),'roots')
