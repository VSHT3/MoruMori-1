exec(open('f3.py').read().split("print('held-out 0.2.6")[0])
def sym(X):  # us minus them, one weight for both sides
    return X
def fitS(base,js,lam=.1,pair=True):
    """each fact as (us - them): opening and endgame weight"""
    def mat(f,b):
        g=(f[:,js].astype(np.float32)-f[:,[j+32 for j in js]].astype(np.float32))/4; ph=((b-3.5)/3.5)[:,None].astype(np.float32); return np.concatenate([g,g*ph],1)
    X=mat(tr[2],tr[3]); y=sg(tr[4]/400); q=sg(tr[base]); w=q*(1-q); XW=X*w[:,None].astype(np.float32)
    d=np.linalg.solve((XW.T@XW).astype(float)+lam*np.eye(X.shape[1]),(XW.T@(y-q).astype(np.float32)).astype(float)); Xh=mat(ho[2],ho[3]); yh=sg(ho[4]/400)
    P=(P0 if base==0 else PH)+400*(mat(ft,Z['b'])@d)
    return d,np.mean((sg(ho[base]+Xh@d)-yh)**2)*1e4,tl(P)
print('us-them weights, on the heads: start %.2f'%(np.mean((sg(ho[1])-sg(ho[4]/400))**2)*1e4))
have=[]
for step in range(10):
    b=min((fitS(1,have+[j])[1],j) for j in range(32) if j not in have); have.append(b[1]); d,h,t=fitS(1,have); n=len(have)
    print('+ %-12s held-out %.2f | %s'%(NAMES[b[1]],h,t),' cp:',' '.join(f'{NAMES[j]} {100*(d[i]-d[n+i]):+.0f}/{100*(d[i]+d[n+i]):+.0f}' for i,j in enumerate(have)) if step in(4,9) else '',flush=True)
print('all 32 symmetric',fitS(1,list(range(32)))[1:])
