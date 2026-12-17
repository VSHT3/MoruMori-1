from solve import *
def load1(x,noisy,part):  # keep only heads 1-4 to save memory
    a=load(x,noisy,part); return a
tq=add([((x,0,'tr'),1) for x in 'ABC']); 
def hier(A,g,lam,lam2,keys=(1,2,3,4)):
    """per head T[k] shared by phases plus D[p,k] with its own, stronger shrinkage"""
    out=heads(A,g,lam,keys)
    for it in range(6):
        for k in keys:
            T=out[k::5].copy()
            # given the mean, each phase solves its own, then the mean is updated
            if it==0: mean=T.mean(0)
            else: mean=means[k]
            S=[np.linalg.solve(A[5*p+k].astype(float)+lam2*np.eye(1537),g[5*p+k]+lam2*mean) for p in range(8)]
            m=sum(S)*lam2/(8*lam2+lam)
            if it==0: means=globals().setdefault('means',{})
            means[k]=m
            for p in range(8): out[5*p+k]=S[p]
    return out
ho=[(n,[load(x,z,'ho') for x in 'ABC']) for n,z in (('quiet',0),('noisy',1))]
def show(n,D):
    s=f'{n:30s}'
    for nm,H in ho: s+=f' {nm} '+' '.join(f'{gain(h,D):6.2f}' for h in H)
    print(s+' | '+' '.join(f'{v:6.1f}' for v in truths(D)[:4])+'  x%.2f %.0f'%tuple(truths(D)[4:]),flush=True)
print('change of held-out loss on A B C | truth game beside tree noisy'); show('0.2.6',np.zeros((40,1537)))
for lam in (3,10,30,100): show(f'Q lam {lam}',heads(tq[0],tq[1],lam,(1,2,3,4)))
for l2 in (100,300,1000): globals().pop('means',None); D=hier(tq[0],tq[1],10,l2); show(f'Q hier 10/{l2}',D)
np.save('D_Q.npy',heads(tq[0],tq[1],10,(1,2,3,4)))
for w in (0.3,1.0):
    tn=[tq[0].copy(),tq[1].copy()]
    for x,ww in (('A',1),('B',1),('C',.3)):
        a=load(x,1,'tr'); tn[0]+=a[0]*np.float32(w*ww); tn[1]+=a[1]*w*ww
    for lam in (10,30):
        D=heads(tn[0],tn[1],lam,(1,2,3,4)); show(f'Q+noisy*{w} lam {lam}',D)
    np.save(f'D_N{w}.npy',D); 
    D0=heads(tn[0],tn[1],10); show(f'Q+noisy*{w} all 5 heads',D0); del tn
