import io,os,contextlib
with contextlib.redirect_stdout(io.StringIO()):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'rfp.py')).read().split("print('wrong cuts")[0])
err_=err
# ---- reverse futility: a base margin and cheap shifts
nm=['ttalpha','cut','nott','plate','corrup','preduced','improving','ttnoisy','opening','ttbeta','ttpv','ttdeep','extended','corrbig']
b,s=fit(X(tr,nm),err_(tr)); sl=sum(b[1+i] for i,k in enumerate(K) if k<70); sh={n:-100*b[len(b)-len(nm)+i]/sl for i,n in enumerate(nm)}
print('rfp shifts',{n:round(v) for n,v in sh.items()})
def linear(a): return a['margin']-facts(a,nm)@np.array([sh[n] for n in nm])
z=linear(ho); d=ho['depth'].astype(int); w=ev(d); n=ho['nf'].astype(float); e=err_(ho); imp=facts(ho,['improving'])[:,0]; now=(ho['margin']>=71*(d-imp))&(d<=8)
for D in (8,12,14):
    for M in (40,55,70,85,100): c=(z>=M)&(d<=D)&(ho['margin']>0); print(f'  shifted margin >= {M}, depth <= {D}: nodes saved x{(w*n)[c].sum()/(w*n)[now].sum():.2f}, wrong {100*(w*e)[c].sum()/(w*e)[now].sum():.0f}%')
with contextlib.redirect_stdout(io.StringIO()):
    import quiet as Q
# ---- quiet gate: a compact form. table[depth][number] + gap part + history + exchange
import numpy as np
def XQ(a):
    d=np.minimum(a['depth'].astype(int),14); ld=np.log(d).astype(np.float32); lt=np.log(np.maximum(a['tried'],1)).astype(np.float32); g=np.clip(a['margin'],-400,400).astype(np.float32)/100; h=np.clip(a['hist'],-24000,24000).astype(np.float32)/8192
    ex=((a['flags']>>5)&1).astype(np.float32); ev_=facts(a,['evasion'])[:,0]
    c=[np.ones(len(a),np.float32)]+[(d==k).astype(np.float32) for k in range(2,15)]+[lt,lt*lt,lt*ld,g,np.minimum(g,0),g*ld,np.minimum(g,0)*ld,np.maximum(g-1,0),np.minimum(g+2,0),h,np.minimum(h,0),ex,ev_]
    return np.stack(c,1).astype(np.float32)
NQ=['1']+[f'd{k}' for k in range(2,15)]+'lt lt2 ltld g gneg gld gnegld g1 g-2 h hneg ex ev'.split()
bq,sq=fit(XQ(Q.tr),Q.hit(Q.tr)); zq=XQ(Q.ho)@bq.astype(np.float32); Q.eval_rule('compact gate',zq,Q.ho); print({n:round(float(v),3) for n,v in zip(NQ,bq)})
dq=np.minimum(Q.ho['depth'].astype(int),14); nq=Q.ho['nf'].astype(float); kp=(Q.ho['flags']>>2)==0
for f in (0.8,0.9,1.0):
    t=[]
    for k in range(1,15):
        q=dq==k; o=np.argsort(-zq[q]); cn=np.cumsum(nq[q][o]); i=min(np.searchsorted(cn,f*nq[q&kp].sum()),q.sum()-1); t.append(float(zq[q][o][i]))
    print('thresholds at nodes x%.1f'%f,[round(v,2) for v in t])
np.savez('gate.npz',b=bq,names=NQ)
