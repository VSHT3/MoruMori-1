"""fitlib.py: councils of our own nets fitted to the results of our own games. One weight a net and a tempo for each of the eight piece groups, squared error in winning chances, ridge towards the start."""
import os,numpy as np
H=os.path.expanduser; S=lambda x:1/(1+np.exp(-np.clip(x,-30,30)))
class Set:
    def __init__(s,name):
        z=np.load(H('~/netlab/ownrows.npz') if name=='old' else H('~/council/today.npz')); s.y,s.pc,s.g=z['y'],z['pc'],z['g']; s.own=z['own']/100; s.NG=s.g.max()+1; s.bk=np.minimum((s.pc-2)//4,7); s.F=np.random.default_rng(4).integers(0,2,s.NG)[s.g]
        E=np.load(H('~/council/ev-%s.npz'%name)); s.E={k:E[k].astype(np.float64) for k in E.files}
        for n in ('s192','a256'):
            f=H('~/council/att-%s-%s.npy'%(n,name))
            if os.path.exists(f): s.E[n]=np.load(f).astype(np.float64)
        if name=='new': s.c=z['c']
        if name=='old':
            f=H('~/plab/gens.npz'); s.gen=np.load(f)['gen'] if os.path.exists(f) else None
def gn(X,y,w0,lam,tempo=True,it=12):
    """min sum (S(Xw - t) - y)^2 + lam*n*|D(w-w0)|^2 (D: spread of each column), Gauss-Newton"""
    A=np.c_[X,-np.ones(len(X))] if tempo else X; w=np.r_[w0,0.] if tempo else w0.copy(); c=w.copy(); d=np.r_[X.std(0)**2,1.] if tempo else X.std(0)**2; pen=np.diag(lam*len(X)*d*np.r_[np.ones(X.shape[1]),np.zeros(int(tempo))])
    for _ in range(it):
        p=S(A@w); q=p*(1-p); J=A*q[:,None]; st=np.linalg.solve(J.T@J+pen+1e-9*np.eye(len(w)),J.T@(p-y)+pen@(w-c)); w=w-st
        if abs(st).max()<1e-6: break
    return w
def ci(s,d,q=None):
    q=slice(None) if q is None else q; g=s.g[q]; a=np.bincount(g,d[q],s.NG); c=np.bincount(g,minlength=s.NG); m=a.sum()/c.sum(); return 1e5*m,1.96e5*np.sqrt(((a-m*c)**2).sum())/c.sum()
def fitgroups(X,y,bk,w0,lam,tempo): return np.array([gn(X[bk==b],y[bk==b],w0,lam,tempo) for b in range(8)])
def apply(X,bk,W,tempo): return S((X*W[bk,:X.shape[1]]).sum(1)-(W[bk,-1] if tempo else 0))
def cross(s,X,lam=0.,tempo=False,w0=None):
    w0=np.full(X.shape[1],1/X.shape[1]) if w0 is None else w0; p=np.empty(len(s.y))
    for f in (0,1): a=s.F!=f; b=~a; p[b]=apply(X[b],s.bk[b],fitgroups(X[a],s.y[a],s.bk[a],w0,lam,tempo),tempo)
    return p
def sized(s,names,ref='pp1024g8s'):
    """sizes per piece group matched to the reference"""
    r=s.E[ref]; return np.stack([s.E[n]*np.array([np.abs(r[s.bk==b]).mean()/np.abs(s.E[n][s.bk==b]).mean() for b in range(8)])[s.bk] for n in names],1)
