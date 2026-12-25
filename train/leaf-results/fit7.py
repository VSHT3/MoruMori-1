"""fit7.py: the arm's sizes: all kinds at once, results of leaves; checked across the sets, then fitted on both"""
exec(open('cure.py').read()); import pickle; W=pickle.load(open('W.pkl','rb')); F=eval(open('fields.txt').read()); a=np.load('fit.npz'); b=np.load('fitb.npz'); A={k:a[k] for k in a.files}; B={k:b[k] for k in b.files}
def tell2(d,w):
    m=d['lot']; L=d['L'][m]; X=d['X'][m]; y=d['y'][m]; g=np.unique(d['g'][m],return_inverse=True)[1]; e0=(S(L)-y)**2; f=1+X@w
    out=[]
    # sizes by men stay: one factor a group brings the mean size back
    bb=d['b8'][m]; r=np.array([np.abs(L[bb==k]).sum()/max(np.abs(L[bb==k]*f[bb==k]).sum(),1e-9) for k in range(8)]); return '%+.1f +/- %.1f (as fitted), %+.1f +/- %.1f (sizes by men given back)'%(*ci(e0-(S(L*f)-y)**2,g),*ci(e0-(S(L*f*r[bb])-y)**2,g))
for lam in (10,30,100):
    w1=fitk(A['L'],A['X'],A['y'],lam=lam); w2=fitk(B['L'],B['X'],B['y'],lam=lam); print('penalty',lam,'| from set one, on set two',tell2(B,w1),'| from set two, on set one',tell2(A,w2),flush=True)
w2=fitk(B['L'],B['X'],B['y'],lam=30); W['leaf2']=w2
w7=fitk(np.r_[A['L'],B['L']],np.r_[A['X'],B['X']],np.r_[A['y'],B['y']],lam=30); W['w7']=w7; pickle.dump(W,open('W.pkl','wb'))
M=np.zeros((14,10))
for i in range(14): M[i,:SZ[i]]=w7[off[i]:off[i]+SZ[i]]
open('W7.txt','w').writelines(' '.join('%.6f'%x for x in r)+'\n' for r in M)
al=[]; X=np.r_[A['X'],B['X']]; L=np.r_[A['L'],B['L']]; y=np.r_[A['y'],B['y']]; g=np.unique(np.r_[A['g'],B['g']+10**6],return_inverse=True)[1]; lot=np.r_[A['lot'],B['lot']]; NG=g.max()+1
def fit1(m):
    x,t,h=L[m],y[m],g[m]; f=1.
    for _ in range(20): p=S(f*x); j=p*(1-p)*x; f-=np.clip((j*(p-t)).sum()/(j*j).sum(),-.5,.5)
    p=S(f*x); j=p*(1-p)*x; u=np.bincount(h,j*(p-t),NG); return f,1.96*np.sqrt((u*u).sum())/(j*j).sum()
print('\n| Kind | Leaves by lot | Factor there | Entry in the label |\n|---|---|---|---|')
for i,(n,vs) in enumerate(F):
    print('| **%s** | | | |'%n)
    for v,t in enumerate(vs):
        k=off[i]+v; m=lot&(X[:,k]>0); print('| %s | %s | %s | %+.2f |'%(t,format(int(m.sum()),','),'%.2f ± %.2f'%fit1(m) if m.sum()>150 else 'few',w7[k]))
