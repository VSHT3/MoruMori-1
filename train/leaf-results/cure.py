"""cure.py: the label's cure in numbers. Council of four (arm 4's label) x factor by kind, fitted on OUR SELF-PLAY only (every row / entries), read on strong entries; and how much of it lies INSIDE one search tree. AdvantageLab"""
import os,sys,subprocess,numpy as np
S=lambda x:1/(1+np.exp(-np.clip(x,-30,30))); G=['pp1024g8s','pp1024g8xs','pp1024g8ds','pp1024g8bs']; SZ=[4,5,10,3,3,3,3,5,5,3,6,5,2,3]; off=np.cumsum([0]+SZ)[:-1]; P=sum(SZ)
class Set:
    def __init__(s,f):
        s.f=f; s.R=np.fromfile(f+'.bin',np.uint8).reshape(-1,32); s.n=len(s.R); s.pc=np.bitwise_count(s.R[:,:8].copy().view('<u8')[:,0]).astype(int); s.bk=np.minimum((s.pc-2)//2,15); s.b8=np.minimum((s.pc-2)//4,7)
        if os.path.exists(f+'.npz'): z=np.load(f+'.npz'); s.y=z['y']; s.g=z['g'].astype(np.int64); s.z=z
        K=[]
        for t in (1,-1):
            np.full(s.n,t,'<i2').tofile(f+'.t'); subprocess.run(['./kinds2',f+'.bin',f+'.t',f+'.k'],check=True); k=np.fromfile(f+'.k',np.uint8).reshape(-1,16)[:,1:15]; X=np.zeros((s.n,P),np.float32)
            for i,o in enumerate(off): X[np.arange(s.n),o+k[:,i]]=1
            K.append(X)
        s.K=K
    def raw(s,n): return np.fromfile('%s-%s.i16'%(s.f,n),'<i2')/8.
    def four(s): return sum(s.raw(n) for n in G)/4
    def X(s,x): return np.where((x>=0)[:,None],s.K[0],s.K[1])
def curve(x,y,bk):
    x=np.clip(x/100,-15,15); L=np.empty(len(x))
    for b in range(16):
        q=np.flatnonzero(bk==b)
        if len(q)<1000: L[q]=x[q]; continue
        a=x[q]; X=np.stack([np.ones_like(a),a,a*np.minimum(abs(a),4)/4,a*np.minimum(abs(a),1.5)/1.5],1); w=np.array([0,1.,0,0])
        for _ in range(12):
            p=S(X@w); J=X*(p*(1-p))[:,None]; d=np.linalg.solve(J.T@J+1e-6*np.eye(4)*len(q),J.T@(p-y[q])); w-=np.clip(d,-1,1)
            if abs(d).max()<1e-5: break
        L[q]=X@w
    return L
def fitk(L,X,y,lam=30,use=None):
    w=np.zeros(P); pen=np.full(P,float(lam))
    if use is not None: pen[~use]=1e12
    for _ in range(4): p=S((1+X@w)*L); j=(p*(1-p)*L).astype(np.float32); Z=X*j[:,None]; w=w+np.linalg.solve((Z.T@Z).astype(float)+np.diag(pen),(Z.T@(y-p).astype(np.float32)).astype(float)-pen*w)
    return w
def ci(d,g): c=np.bincount(g); s=np.bincount(g,d); m=d.mean(); return 1e5*m,1.96e5*np.sqrt(((s-m*c)**2).sum())/len(d)
def tell(s,x,ref):
    d=(S(curve(x,s.y,s.bk))-s.y)**2-ref; ph=np.digitize(s.pc,[11,17,25]); return '%+6.1f +/- %.1f | '%ci(d,s.g)+' '.join('%+6.1f'%(1e5*d[ph==k].mean()) for k in range(4))
use=np.ones(P,bool); use[off[12]:off[12]+2]=False # opposite wings does not stand
