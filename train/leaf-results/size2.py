"""size2.py: InputMind's table by kind on strong games. For every kind: factor on the score's logit that fits the results best (squared error), margin 95% by pair of games. own curve by men first, as size.py does.
size2.py SET NAME=SCORE.i16,KINDS.u8 ... ; SET has g.i32 res.u8 s.bin"""
import sys,os,pickle,numpy as np
from concurrent.futures import ThreadPoolExecutor
FIELDS=eval(open('fields.txt').read()); S=lambda x:1/(1+np.exp(-x))
D=sys.argv[1]; g=np.fromfile(D+'/g.i32','<i4'); g=np.unique(g,return_inverse=True)[1]; NG=g.max()+1; y=np.fromfile(D+'/res.u8',np.uint8)/2.; n=len(y); R=np.memmap(D+'/s.bin',np.uint8,'r').reshape(-1,32); pc=np.bitwise_count(np.array(R[:,:8]).view('<u8')[:,0]).astype(int); bk=np.minimum((pc-2)//2,15)
OK=np.ones(n,bool)
if os.path.exists(D+'/ok.u8'): OK=np.fromfile(D+'/ok.u8',np.uint8)>0
wt=None
def base(f,ok):
    x=np.clip(np.fromfile(f,'<i2')/800.,-15,15); L=np.empty(n)
    for b in range(16):
        q=bk==b; m=np.flatnonzero(q&ok)
        if len(m)<1000: L[q]=x[q]; continue
        F=lambda a:np.stack([np.ones_like(a),a,a*np.minimum(abs(a),4)/4,a*np.minimum(abs(a),1.5)/1.5],1); X=F(x[m]); w=np.array([0,1.,0,0])
        for _ in range(15):
            p=S(X@w); J=X*(p*(1-p))[:,None]; d=np.linalg.solve(J.T@J+1e-6*np.eye(4)*len(m),J.T@(p-y[m])); w-=np.clip(d,-1,1)
            if abs(d).max()<1e-5: break
        L[q]=F(x[q])@w
    return L
def fit(L,m):
    x,t,h=L[m],y[m],g[m]; f=1.
    for _ in range(20):
        p=S(f*x); j=p*(1-p)*x; A=(j*j).sum(); d=(j*(p-t)).sum()/A; f-=np.clip(d,-.5,.5)
        if abs(d)<1e-5: break
    p=S(f*x); j=p*(1-p)*x; u=np.bincount(h,j*(p-t),NG); off=(S(x)-t)**2-(p-t)**2; return f,1.96*np.sqrt((u*u).sum())/(j*j).sum(),1e5*off.mean(),len(np.unique(h)),len(m)
if __name__=='__main__':
    out={}
    for a in sys.argv[2:]:
        nm,z=a.split('='); s,k=z.split(','); K=np.fromfile(k,np.uint8).reshape(-1,16); L=base(s,OK); np.save('%s/L-%s.npy'%(D,nm),L.astype(np.float32))
        def job(q):
            i,v=q; m=np.flatnonzero((K[:,i]==v)&OK); return (nm,i,v),(fit(L,m) if len(m)>=300 else (np.nan,np.nan,np.nan,len(np.unique(g[m])),len(m)))
        with ThreadPoolExecutor(5) as P: out.update(P.map(job,[(i+1,v) for i,(_,vs) in enumerate(FIELDS) for v in range(len(vs))]))
    pickle.dump(out,open(D+'/size2.pkl','wb')); names=[a.split('=')[0] for a in sys.argv[2:]]; old={}
    for i,(F,vs) in enumerate(FIELDS):
        print('\n**%s** | rows, games |'%F,' | '.join(names),'| self-play net, own')
        for v,w in enumerate(vs):
            r=[out[x,i+1,v] for x in names]; o=old.get((i+1,v)); print('| %s | %d, %d | '%(w,r[0][4],r[0][3])+' | '.join('%.2f +/- %.2f (%.0f)'%q[:3] for q in r)+(' | %.2f+/-%.2f, %.2f+/-%.2f |'%(o[1][0],o[1][1],o[3][0],o[3][1]) if o else ' | |'),flush=True)
