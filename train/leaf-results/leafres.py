"""leafres.py: labels and nets read against RESULTS on tree leaves played out, on roots played out, and t for the pairs. AdvantageLab"""
exec(open('cure.py').read()); import pickle,ctypes,sys
from pairs2 import rd
W=pickle.load(open('W.pkl','rb')); B_=os.environ.get('PS',''); z=np.load('play%s.npz'%B_); s=Set('pl%s'%B_); N=s.n; y=np.full(N,np.nan); q=np.zeros(N,bool); own=np.full(N,np.nan); la=np.full(N,np.nan); plies=np.zeros(N)
raw=b''.join(open(f,'rb').read() for f in {'':['play.out'],'b':['playb.out','playc.out'],'s':['plays.out','playt.out']}[B_] if os.path.exists(f)); o=0; DT=np.dtype([('s','<i2'),('e','<i2'),('men','u1'),('fl','u1'),('d','u1'),('_','u1'),('n','<u4'),('tiny','<u2'),('us','<u2'),('occ','<u8'),('pc','u1',16)])
while o+8<=len(raw):
    k=int.from_bytes(raw[o+4:o+6],'little'); i=int.from_bytes(raw[o:o+4],'little')
    if o+8+40*k>len(raw): break
    if k: a=np.frombuffer(raw,DT,k,o+8); y[i]=raw[o+6]/2; q[i]=(a['fl'][0]&3)==0; own[i]=a['s'][0]; v=a['s'][(a['fl']&1)==0][:25]; c=S(v/400.); w=.1*.9**np.arange(len(c)); w[-1]=.9**(len(c)-1); la[i]=(w*c).sum(); plies[i]=k
    o+=8+40*k
sg=np.where(s.R[:,27]&1,-1,1); yw=y.copy(); y=np.where(sg>0,y,1-y); typ=z['typ']; g=np.unique(z['game'],return_inverse=True)[1]; done=~np.isnan(y)&q; print('played',(~np.isnan(yw)).sum(),'quiet',done.sum(),'plies %.0f'%plies[done].mean(),'draws %.2f'%(y[done]==.5).mean(),[int((done&(typ==t)).sum()) for t in range(3)])
own=own*sg; F=eval(open('fields.txt').read())
os.environ['NET0']='nets/rv768-q.nnue'; lib=ctypes.CDLL('./zoo5.so'); lib.zoo_eval.argtypes=[ctypes.c_char_p,ctypes.c_void_p,ctypes.c_long,ctypes.c_void_p,ctypes.c_int]; mem='pl%s-ans.npz'%B_; MEM=dict(np.load(mem)) if os.path.exists(mem) else {}
def net(n):
    if n not in MEM: o=np.empty(N,np.float32); assert lib.zoo_eval(('nets/%s.nnue'%n).encode(),np.ascontiguousarray(s.R).ctypes.data,N,o.ctypes.data,6)>0,n; MEM[n]=o.copy()
    return MEM[n].astype(float)
b8=np.clip((s.pc-2)//4,0,7)
def cur(x,m): # curve by men on the rows m
    x=np.clip(x/100,-15,15); L=np.zeros(N); f=lambda a:np.stack([np.ones_like(a),a,a*np.minimum(abs(a),4)/4,a*np.minimum(abs(a),1.5)/1.5],1)
    for b in range(8):
        k=m&(b8==b)
        if k.sum()<50: continue
        X=f(x[k]); w=np.array([0,1.,0,0]); R=1e-3*k.sum()*np.eye(4)
        for _ in range(12): p=S(X@w); J=X*(p*(1-p))[:,None]; w-=np.clip(np.linalg.solve(J.T@J+R,J.T@(p-y[k])+R@(w-[0,1,0,0])),-1,1)
        L[b8==b]=f(x[b8==b])@w
    return L
tr=np.unique(z['root'],return_inverse=True)[1]
def inn(v,m): c=np.bincount(tr[m],minlength=tr.max()+1); s_=np.bincount(tr[m],v[m],tr.max()+1); return v[m]-(s_/np.maximum(c,1))[tr[m]]
def err(L,m,inside):
    p=S(L)
    if not inside: return (y[m]-p[m])**2
    return (inn(sg*(y-.5),m)-inn(sg*(p-.5),m))**2
if __name__=='__main__':
    c=sum(net(n) for n in G)/4; Xc=s.X(c); cand={'cure, entries':c*(1+Xc@W['entries']),'cure, every row':c*(1+Xc@W['every row']),'cure, strong games':c*(1+Xc@W['strong']),'own 3,600 nodes':own}
    for n in 'council-arm4 council-arm3 council-arm0 pp1024g8ds pp1024g8s rv768-q jp-headL res-h5 res-h9 res-h7 res-h7wr res-h7lt res-f1 r2 r1 r0 o768s hl-base hl-m6 hl-q1 a256'.split():
        if os.path.exists('nets/%s.nnue'%n): cand[n]=net(n)
    np.savez(mem,**MEM); M={'leaves by lot':(done&(typ==0),0),'the same, inside a tree':(done&(typ==0),1),'roots':(done&(typ==2),0)}; mg=np.zeros(N,bool)
    B={}
    print('units against the council of four, results of playing out; minus = better'); print('%-20s'%'',' | '.join('%-24s'%k for k in M)); E0={}
    for k,(m,i) in M.items(): E0[k]=err(cur(c,m),m,i)
    print('%-20s'%'council, error',' | '.join('%-24.0f'%(1e5*E0[k].mean()) for k in M)); E={}
    for n,x in cand.items():
        E[n]={k:err(cur(x,m),m,i) for k,(m,i) in M.items()}; print('%-20s'%n,' | '.join('%+7.1f +/- %-12.1f'%ci(E[n][k]-E0[k],np.unique(g[m],return_inverse=True)[1]) for k,(m,i) in M.items()),flush=True)
    for a,b in (('council-arm3','council-arm4'),('council-arm4','council-arm0'),('res-h9','res-h5'),('res-h7wr','res-h7'),('jp-headL','rv768-q'),('r2','r0'),('hl-m6','hl-base')):
        if a in E and b in E: print('%-28s'%(a+' - '+b),' | '.join('%+7.1f +/- %-12.1f'%ci(E[a][k]-E[b][k],np.unique(g[m],return_inverse=True)[1]) for k,(m,i) in M.items()))
    # the pairs
    cur2=cur(c,done&(typ==0)); p=S(cur2); m=done&(typ==1); root=z['root']; 
    for nm in ('entries','every row','strong'):
        d=sg*(S(cur2*(1+Xc@W[nm]))-p); pw=sg*(p-.5); yy=sg*(y-.5); o=np.flatnonzero(m); o=o[np.argsort(root[o],kind='stable')]; r=root[o]; st=np.flatnonzero(r[1:]==r[:-1]); a,b=o[st],o[st+1]; dd=d[a]-d[b]; res=(yy[a]-yy[b])-(pw[a]-pw[b]); t=(dd*res).sum()/(dd*dd).sum(); h=np.unique(g[a],return_inverse=True)[1]; u=np.bincount(h,dd*(res-t*dd)); print('pairs, cure from %-10s: %d pairs, mean gap %.4f, t = %.2f +/- %.2f'%(nm,len(a),abs(dd).mean(),t,1.96*np.sqrt((u*u).sum())/(dd*dd).sum()))
    # size by kind on leaves and on roots
    print('factor by kind (named by the council): leaves by lot and pairs | leaves by lot | roots')
    LL=cur(c,done&(typ==0)); LR=cur(c,done&(typ==2)); idx=np.where((c>=0)[:,None],np.stack([s.K[0][:,off[i]:off[i]+SZ[i]].argmax(1) for i in range(14)],1),np.stack([s.K[1][:,off[i]:off[i]+SZ[i]].argmax(1) for i in range(14)],1))
    def fit(L,m):
        x,t,h=L[m],y[m],np.unique(g[m],return_inverse=True)[1]; f=1.
        for _ in range(20): p=S(f*x); j=p*(1-p)*x; f-=np.clip((j*(p-t)).sum()/(j*j).sum(),-.5,.5)
        p=S(f*x); j=p*(1-p)*x; u=np.bincount(h,j*(p-t)); return f,1.96*np.sqrt((u*u).sum())/(j*j).sum()
    for i,(a,vs) in enumerate(F):
        for v,w in enumerate(vs):
            k=idx[:,i]==v; o=[]
            for L,m in ((LL,done&(typ<2)),(LL,done&(typ==0)),(LR,done&(typ==2))): m=m&k; o.append('%5d  %.2f +/- %.2f'%((m.sum(),)+fit(L,m)) if m.sum()>=80 else '%5d        few    '%m.sum())
            print('%-32s %-28s'%(a[:32],w[:28]),' | '.join(o))
