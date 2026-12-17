from lib import *
import sys
a=load([f't{i}.rec' for i in range(4)],1); rng=np.random.default_rng(0); print(len(a))
r=a['full'].astype(int)-a['short']; miss=((a['flags']&3)==2); false=((a['flags']&3)==1); high=(a['flags']&2)>0
print('full search beats alpha %.2f%%, reduced missed %.1f%% of those; false alarms %.2f%%'%(100*high.mean(),100*miss.sum()/high.sum(),100*false.mean()))
for k in range(0,9):
    m=r==k
    if m.sum()>5000: print('  plies off',k,'n',m.sum(),'P(high) %.2f%% P(miss) %.2f%% nodes reduced %.0f full %.0f'%(100*high[m].mean(),100*miss[m].mean(),a['ns'][m].mean(),a['nf'][m].mean()))
names=[n for n in NODE if n not in('bias',)]+MOVE
quiet=1-facts(a,['capture'])[:,0]
def design(a,r):
    d=a['depth'].astype(np.float32); ld=np.log(d); lt=np.log(np.maximum(a['tried'],1)).astype(np.float32); q=(a['flags']&0)
    q=1-facts(a,['capture'])[:,0]; h=a['hist']/8192
    dep=[((a['depth']==k) if k<16 else (a['depth']>=16)).astype(np.float32) for k in range(3,17)]
    cols=[np.ones(len(a),np.float32)]+dep+[lt,lt*ld,q*lt,np.clip(h,-3,3)*q,np.clip(h,-3,3)*(1-q),(a['spare'][:,1]>3).astype(np.float32),np.clip(a['margin'],-400,400)/100.]
    n=['1']+[f'd{k}' for k in range(3,17)]+['lt','ltld','qlt','hist_q','hist_n','cutoffs','gap']
    F=facts(a,names); return np.concatenate([np.stack(cols,1).astype(np.float32),F,r[:,None].astype(np.float32)],1),n+names+['plies']
sel=r<=7
sub=np.where(sel)[0]; X,cn=design(a[sub],r[sub]); y=miss[sub].astype(np.float32)
nodes=(a['ns']+np.where(a['flags']&1,a['nf'],0))[sub].astype(np.float32)
bA,sA=fit(X,y); l0=np.linalg.lstsq((X.T@X).astype(float)+np.eye(X.shape[1]),(X.T@np.log(np.maximum(nodes,1))).astype(float),rcond=None)[0]
bN,sN=fit(X,np.minimum(nodes,5000),link='poisson',start=l0)
i=cn.index('plies'); beta,gam=bA[i],-bN[i]; print('a ply more: odds of a miss x%.2f (beta %.3f+-%.3f), nodes x%.2f'%(np.exp(beta),beta,sA[i],np.exp(-gam)))
cur=dict(cut=2048,improving=-1024,pv=-1024,ttpv=-1024,check=-1024,ttnoisy='1024 quiet',cutoffs=1024,hist_q=-8192/8518*1024,hist_n=-8192/6398*1024)
share=X.mean(0); out=[]
for j,n in enumerate(cn):
    if n in('1','plies') or n.startswith('d') and n[1:].isdigit(): continue
    s=(bN[j]-bA[j])/(beta+gam); e=np.hypot(sA[j],sN[j])/(beta+gam); out.append((n,share[j],bA[j],bN[j],s,e))
np.savez('lmr_fit.npz',cn=cn,bA=bA,bN=bN,sA=sA,sN=sN)
print(f"{'fact':12s} share  log-odds miss  log nodes  => plies   now")
for n,sh,x,z,s,e in sorted(out,key=lambda t:t[4]): print(f'{n:12s} {sh:5.3f}   {x:+.2f}        {z:+.2f}     {s:+.2f} ±{2*e:.2f}   {cur.get(n,"")if isinstance(cur.get(n,""),str) else "%+.2f"%(cur[n]/1024)}')
