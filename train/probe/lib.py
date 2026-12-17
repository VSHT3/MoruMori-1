import os, re
import numpy as np
DT=np.dtype([('kind','u1'),('depth','u1'),('tried','u1'),('flags','u1'),('short','u1'),('full','u1'),('margin','<i2'),('facts','<u8'),('hist','<i4'),('ns','<u4'),('nf','<u4'),('extra','<i4'),('spare','<i4',3)])
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'../../src/bank.rs')).read(); f=lambda n: re.findall(r'"(\w+)"',re.search(n+r': &\[&str\] = &\[(.*?)\];',src,re.S)[1])
NODE,MOVE=f('NODE'),f('MOVE'); BITS={**{n:k for k,n in enumerate(NODE)},**{n:32+k for k,n in enumerate(MOVE)}}
def load(files,kind):
    out=[]
    for p in files:
        a=np.fromfile(p,DT); out.append(a[a['kind']==kind])
    return np.concatenate(out)
def facts(a,names):
    if not names: return np.zeros((len(a),0),np.float32)
    return np.stack([((a['facts']>>np.uint64(BITS[n]))&np.uint64(1)).astype(np.float32) for n in names],1)
def fit(X,y,link='logit',l2=1.0,it=30,chunk=400000,start=None):
    """damped Newton with a line search; logit, or poisson (log link, matches totals)"""
    n,k=X.shape; y=y.astype(np.float32)
    def dev(b):
        t=0.
        for i in range(0,n,chunk):
            e=np.clip(X[i:i+chunk]@b.astype(np.float32),-25,25).astype(np.float64); yy=y[i:i+chunk]
            t+=(np.logaddexp(0,e)-yy*e).sum() if link=='logit' else (np.exp(e)-yy*e).sum()
        return t+.5*l2*(b[1:]@b[1:])
    if start is None:
        b=np.zeros(k); m=y.mean(); b[0]=np.log(m/(1-m)) if link=='logit' else np.log(m)
    else: b=start.copy()
    f=dev(b)
    for _ in range(it):
        H=np.eye(k)*l2; H[0,0]=1e-6; g=-l2*b; g[0]=0
        for i in range(0,n,chunk):
            x=X[i:i+chunk]; e=np.clip(x@b.astype(np.float32),-25,25)
            if link=='logit': p=1/(1+np.exp(-e)); v=p*(1-p); r=y[i:i+chunk]-p
            else: p=np.exp(e); v=p; r=y[i:i+chunk]-p
            H+=(x*v[:,None]).T@x; g+=x.T@r
        d=np.linalg.solve(H,g); s=1.
        while s>1e-4 and dev(b+s*d)>f: s/=2
        b=b+s*d; f2=dev(b); done=f-f2<1e-3; f=f2
        if done: break
    V=np.linalg.inv(H); se=np.sqrt(np.diag(V))
    if link=='poisson':  # heavy tails: sandwich
        M=np.zeros((k,k))
        for i in range(0,n,chunk):
            x=X[i:i+chunk]; r=y[i:i+chunk]-np.exp(np.clip(x@b.astype(np.float32),-25,25)); M+=(x*(r*r)[:,None]).T@x
        se=np.sqrt(np.diag(V@M@V))
    return b,se
