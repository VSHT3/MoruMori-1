"""leaf2.py: (1) size by men on leaves and on game rows, (2) what a correction by kind fitted ON LEAVES (games in halves) takes off, against the one from game rows, (3) t of the pairs field by field, (4) lab pupils on leaves"""
import re; src=open('leafres.py').read(); exec(src[:src.index("if __name__=='__main__':")]); c=sum(net(n) for n in G)/4; Xc=s.X(c); lot=done&(typ==0); rt=done&(typ==2); pr=done&(typ==1)
print('K of the council by men (cp worth 73%), leaves by lot / roots / strong entries / self-play entries'); et,es=Set('et'),Set('es')
def kf(x,y): 
    f=1.
    for _ in range(30): p=S(f*x/100); j=p*(1-p)*x/100; f-=np.clip((j*(p-y)).sum()/(j*j).sum(),-.3,.3)
    return 100/f
for b in range(8):
    o=[]
    for x,yy,m in ((c,y,lot&(b8==b)),(c,y,rt&(b8==b)),(et.four(),et.y,et.b8==b),(es.four(),es.y,es.b8==b)): o.append('%5.0f'%kf(x[m],yy[m]) if m.sum()>150 else '  few')
    print('  %d to %d men'%(4*b+2,4*b+5),' '.join(o))
def gain(xa,xb,m,inside): 
    d=err(cur(xa,m),m,inside)-err(cur(xb,m),m,inside); return '%+6.1f +/- %.1f'%ci(d,np.unique(g[m],return_inverse=True)[1])
print('gain over the council on leaves by lot, all | inside a tree (plus = better)')
h=(g*2654435761%2**32>>31).astype(int); L=cur(c,lot)
for lam in (30,100,300):
    x2=c.copy()
    for f in (0,1): m=(done&(typ!=2))&(h!=f); w=fitk(L[m],Xc[m],y[m],lam=lam); x2[h==f]=(c*(1+Xc@w))[h==f]
    print('fitted on the other half of the leaves, penalty %3d'%lam,gain(c,x2,lot,0),'|',gain(c,x2,lot,1))
for sh in (.25,.5,.75,1.): x2=c*(1+sh*(Xc@W['entries'])); print('from game rows, share %.2f'%sh,gain(c,x2,lot,0),'|',gain(c,x2,lot,1))
for k in range(4):
    m=lot&(np.digitize(s.pc,[11,17,25])==k); x2=c*(1+Xc@W['entries']); print('  by men, group',k,m.sum(),gain(c,x2,m,0),'|',gain(c,x2,m,1))
print('field by field, the entries of game rows: leaves by lot, all | inside | t in the pairs, share of the pairs\' movement'); p=S(L); o=np.flatnonzero(pr); r=z['root'][o]; o=o[np.argsort(r,kind='stable')]; r=z['root'][o]; st=np.flatnonzero(r[1:]==r[:-1]); a,b=o[st],o[st+1]; pw=sg*(p-.5); yy=sg*(y-.5); full=sg*(S(L*(1+Xc@W['entries']))-p); dt=full[a]-full[b]; res=(yy[a]-yy[b])-(pw[a]-pw[b]); hh=np.unique(g[a],return_inverse=True)[1]
D=np.zeros((len(a),14))
for i,(n,vs) in enumerate(F):
    v=np.zeros(P); v[off[i]:off[i]+SZ[i]]=W['entries'][off[i]:off[i]+SZ[i]]; x2=c*(1+Xc@v); d=sg*(S(L*(1+Xc@v))-p); D[:,i]=d[a]-d[b]; dd=D[:,i]; t=(dd*res).sum()/(dd*dd).sum(); u=np.bincount(hh,dd*(res-t*dd)); print('%-42s'%n,gain(c,x2,lot,0),'|',gain(c,x2,lot,1),'| alone t %.2f +/- %.2f, %.0f%%'%(t,1.96*np.sqrt((u*u).sum())/(dd*dd).sum(),100*(dd*dt).sum()/(dt*dt).sum()))
use=[i for i in range(14) if (D[:,i]**2).sum()>1e-9]; X=D[:,use]; H=np.linalg.inv(X.T@X+1e-3*np.eye(len(use))); co=H@X.T@res; e=res-X@co; U=np.zeros((hh.max()+1,len(use))); np.add.at(U,hh,X*e[:,None]); se=np.sqrt(np.diag(H@(U.T@U)@H)); print('all fields at once, t of each:'); [print('  %-42s %.2f +/- %.2f'%(F[i][0],q,1.96*w)) for i,q,w in zip(use,co,se)]
n=np.load('lab/h-n.npy')
import glob
lab={f[4:-9]:400*np.log(q/(1-q)) for f in sorted(glob.glob('lab/*.last.f32')) for q in [np.fromfile(f,'<f4',count=int(n[1]),offset=4*int(n[0])).astype(float).clip(1e-6,1-1e-6)]}
for k,x in lab.items():
    if k!='four-s1': print('pupil %-14s against four-s1: leaves'%k,gain(lab['four-s1'],x,lot,0),'| inside',gain(lab['four-s1'],x,lot,1),'| roots',gain(lab['four-s1'],x,rt,0))
