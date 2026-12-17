# normal equations of the output layer's residual, one block per (phase, what can be won)
import sys,time; from common import *
def run(x):
    R=np.memmap(f'lab_data/{x}.bin',dtype=np.uint8,mode='r'); R=R[:len(R)//32*32].reshape(-1,32); fl=np.fromfile(f'lab_data/{x}.flags',np.uint8)
    n=min(len(R),len(fl)); t0=time.time(); rng=np.random.default_rng(1)
    for noisy in (0,1):
        I=np.where(((R[:n,27]&2)>0)==bool(noisy))[0]
        # hold out whole stretches of the file, so games do not straddle
        hold=(I//20000)%10==9
        for part,J in (('tr',I[~hold]),('ho',I[hold])):
            if len(J)<1000: continue
            A=np.zeros((40,1537,1537),np.float32); g=np.zeros((40,1537)); c=np.zeros((40,3))
            for i in range(0,len(J),16384):
                r=np.array(R[J[i:i+16384]]); f=np.minimum(fl[J[i:i+16384]]&7,4); u,t,b,s=records(r)
                H=hidden(u,t); p=sg((H*OW[b]).sum(1)+OB[b]); y=sg(s/400); w=p*(1-p)
                H=np.concatenate([H,np.ones((len(H),1),np.float32)],1); key=b*5+f
                for k in np.unique(key):
                    m=key==k; X=H[m]*w[m,None].astype(np.float32); A[k]+=X.T@X; e=(y-p)[m]
                    g[k]+=X.T@e.astype(np.float32); c[k]+=(m.sum(),(e**2).sum(),e.sum())
            np.savez(f'ne_{x}_{noisy}_{part}.npz',A=A,g=g,c=c); print(x,'noisy' if noisy else 'quiet',part,len(J),'loss %.2f'%(c[:,1].sum()/c[:,0].sum()*1e4),'%.0fs'%(time.time()-t0),flush=True)
for x in sys.argv[1:]: run(x)
