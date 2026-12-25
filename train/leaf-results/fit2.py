"""fit2.py: candidates for the arm, fixed on set one and on self-play rows before set two is read"""
src=open('leafres.py').read(); exec(src[:src.index("if __name__=='__main__':")]); c=sum(net(n) for n in G)/4; Xc=s.X(c); lot=done&(typ==0); L=cur(c,lot)
def fitp(L,X,y,w0,lam,fields): # ridge towards w0, only these fields move
    f=np.zeros(P,bool)
    for i in fields: f[off[i]:off[i]+SZ[i]]=True
    w=w0*f; pen=np.where(f,float(lam),1e12)
    for _ in range(5): p=S((1+X@w)*L); j=(p*(1-p)*L).astype(np.float32); Z=X*j[:,None]; w=w+np.linalg.solve((Z.T@Z).astype(float)+np.diag(pen),(Z.T@(y-p).astype(np.float32)).astype(float)-pen*(w-w0*f))
    return w
if __name__=='__main__':
    CON=(2,5,7,8,9); v=np.zeros(P)
    for i in CON: v[off[i]:off[i]+SZ[i]]=W['entries'][off[i]:off[i]+SZ[i]]
    W['held5']=v; W['prior1']=fitp(L[lot],Xc[lot],y[lot],v,60,CON); pickle.dump(W,open('W.pkl','wb')); E0=[err(L,lot,i) for i in (0,1)]; gl=np.unique(g[lot],return_inverse=True)[1]; E1=[err(cur(c,done&(typ<2)),done&(typ==1),i) for i in (0,1)]
    print('on set one itself (fitted ones flatter themselves): leaves by lot all | inside')
    for k in ('entries','held','held5','leaf1','leaf1p','prior1'): x=c*(1+Xc@W[k]); print('%-8s %+.1f +/- %.1f | %+.1f +/- %.1f'%(k,*ci(E0[0]-err(cur(x,lot),lot,0),gl),*ci(E0[1]-err(cur(x,lot),lot,1),gl)))
