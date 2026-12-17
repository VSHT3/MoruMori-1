# additive heads on 0.2.6: weights = W[phase] + D[phase] + T[what can be won], shrunk toward zero
import sys; from common import *
def load(x,noisy,part):
    z=np.load(f'ne_{x}_{noisy}_{part}.npz'); return z['A'],z['g'],z['c']
def add(parts):
    A=g=c=None
    for (x,noisy,part),w in parts:
        a=load(x,noisy,part)
        if A is None: A,g,c=a[0]*np.float32(w),a[1]*w,a[2]*w
        else: A+=a[0]*np.float32(w); g+=a[1]*w; c+=a[2]*w
    return A,g,c
def heads(A,g,lam,keys=range(5)):
    """one addition per head, shared by the phases"""
    T=np.zeros((5,1537))
    for k in keys:
        a=A[k::5].sum(0).astype(np.float64); b=g[k::5].sum(0)
        T[k]=np.linalg.solve(a+lam*np.eye(1537),b)
    return np.tile(T,(8,1))
def phases(A,g,lam):
    """control: one addition per phase, no heads"""
    return np.concatenate([np.repeat(np.linalg.solve(A[5*p:5*p+5].sum(0).astype(np.float64)+lam*np.eye(1537),g[5*p:5*p+5].sum(0))[None],5,0) for p in range(8)])
def gain(X,D):
    """change of the loss (x1e4) on a held-out block, by its quadratic form"""
    A,g,c=X; q=sum(D[k]@(A[k].astype(np.float64)@D[k])-2*g[k]@D[k] for k in range(40)); return q/c[:,0].sum()*1e4
F_,L_,FL_,M_=truth(); Z=np.load('truth.npz'); HH=np.concatenate([Z['H'],np.ones((20000,1),np.float32)],1); KEY=Z['b']*5+np.minimum(FL_&7,4); P0=Z['p']
def truths(D):
    p=P0+400*(HH*D[KEY].astype(np.float32)).sum(1); y=sg(L_[:,1]/400); o=[]
    A=M_['game']|M_['beside']|M_['tree']; s=np.arange(.8,1.4,.02); b=s[np.argmin([np.mean((sg(p[A]*t/400)-y[A])**2) for t in s])]
    return [np.mean((sg(p[M_[n]]*b/400)-y[M_[n]])**2)*1e4 for n in M_]+[b, p[M_['game']&(abs(L_[:,1])<600)].std()]
