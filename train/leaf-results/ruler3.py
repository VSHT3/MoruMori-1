"""ruler3.py: results on tree leaves played out, as a ruler for nets: against the matches we have played, beside results on strong game rows"""
import re; src=open('leafres.py').read(); exec(src[:src.index("if __name__=='__main__':")]); import json
Q=json.load(open('played.json')); PD=np.load('played.npz'); lot=done&(typ==0); lp=done&(typ<2); rt=done&((typ==2) if (typ==2).any() else (typ==0)); names=[k for k in dict.fromkeys(x for q in Q for x in q[:2]) if os.path.exists('nets/%s.nnue'%k) and k+'|T' in PD.files]; ER={}
for k in names:
    x=net(k); ER[k]=[err(cur(x,lp),lp,0),err(cur(x,lp),lp,1),err(cur(x,rt),rt,0)]
np.savez(mem,**MEM); Q=[q for q in Q if q[0] in ER and q[1] in ER]; gl=np.unique(g[lp],return_inverse=True)[1]; gr=np.unique(g[rt],return_inverse=True)[1]; gs=np.load('ev-strong.npz')['g']
A=np.array([[*ci(ER[b][0]-ER[a][0],gl),*ci(ER[b][1]-ER[a][1],gl),*ci(ER[b][2]-ER[a][2],gr),1e5*(PD[b+'|T'].mean()-PD[a+'|T'].mean()),e,m/1.96] for a,b,e,m in Q]); nm=[(a+' - '+b).replace('res-','') for a,b,_,_ in Q]
y_=A[:,7]; w=1/(A[:,8]**2+36); small=np.array([n.startswith('hl-') for n in nm]); near=abs(y_)<=25; al=np.ones(len(nm),bool)
def one(q,cols,t):
    X=A[q][:,cols]; W_=w[q]; Y=y_[q]; f=lambda i:np.linalg.solve((X[i]*W_[i][:,None]).T@X[i]+1e-9*np.eye(len(cols)),(X[i]*W_[i][:,None]).T@Y[i]); n=len(Y); c=f(np.arange(n)); loo=np.array([X[i]@f(np.arange(n)!=i) for i in range(n)]); r=lambda p:np.sqrt((W_*(Y-p)**2).sum()/W_.sum()); cc=np.corrcoef(X@c,Y)[0,1]; print('  %-46s Elo a unit %s | left-out error %.1f (always 0: %.1f) | correlation %+.2f'%(t,' '.join('%+.3f'%v for v in c),r(loo),r(0*Y),cc))
for q,t in ((al,'all'),(near,'within 25 Elo'),(~small,'large nets and tonight'),(~small&near,'large and tonight, within 25')):
    print(t,q.sum(),'pairs'); one(q,[6],'results of strong game rows'); one(q,[4],'results of roots played out'); one(q,[0],'results of leaves, all'); one(q,[2],'results of leaves, inside a tree'); one(q,[2,6],'inside a tree and game rows'); one(q,[0,2],'leaves all and inside')
print('%-34s %-18s %-18s %-10s %s'%('pair, units better','leaves, all','inside a tree','game rows','played'))
for i in np.argsort(-y_): print('%-34s %+6.0f +/- %-6.0f %+6.0f +/- %-6.0f %+6.0f      %+.1f +/- %.1f'%(nm[i],*A[i,:4],A[i,6],y_[i],1.96*A[i,8]))
