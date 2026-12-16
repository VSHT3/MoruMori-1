import numpy as np,netio
N=netio.net();hd,h=netio.tree('lab_data/tree.bin')
ROOT,SEQ,STM,PLY,PCS,RAW,THR,DEP=range(8)
b=np.minimum((hd[:,PCS]-2)//4,7)
K=400/(255*255*N['qb'])
def contrib(idx):
    x=h[idx].astype(np.float32);x*=x;W=N['ow'][b[idx]].astype(np.float32);s=hd[idx,STM]
    w=np.where(s[:,None]==0,W,np.roll(W,-768,1))  # white view weights first
    return x,w*K
t=np.arange(0,len(hd),97);x,w=contrib(t);E=(x*w).sum(1)+N['ob'][b[t]]*K*255
print('reproduces engine eval: max diff %.1f cp'%abs(E-hd[t,RAW]).max())
res={k:[] for k in (64,128,192,256,384,512)};act=[];dead=[];nd=[]
import collections
bydist=collections.defaultdict(list)
for r in range(hd[:,ROOT].max()+1):
    I=np.where(hd[:,ROOT]==r)[0]
    if len(I)<500: continue
    c=I[:len(I)//5];te=I[len(I)//5:]
    xc,wc=contrib(c);xt,wt=contrib(te)
    act.append((xt>0).mean());a=(xc>0).mean(0);dead.append((a==0).mean());nd.append((xt[:,a==0]>0).mean())
    v=(xc*wc).var(0);m=xc.mean(0);full=(xt*wt).sum(1);ok=abs(hd[te,RAW])<600
    for k in res:
        keep=np.zeros(1536,bool)
        for p in (0,768): keep[p+np.argsort(-v[p:p+768])[:k]]=True
        ap=(xt[:,keep]*wt[:,keep]).sum(1)+(m[~keep]*wt[:,~keep]).sum(1)
        e=(ap-full)[ok];res[k].append((np.sqrt((e**2).mean()),np.median(abs(e)),np.percentile(abs(e),90)))
print('neurons active per position %.3f; never active in early tree %.3f, and those fire later %.4f of the time'%(np.mean(act),np.mean(dead),np.mean(nd)))
for k in res: print(f'keep {k:3d}/768 per side: rms %.1f  median %.1f  p90 %.1f cp'%tuple(np.mean(res[k],0)))
