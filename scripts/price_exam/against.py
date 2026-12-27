"""against.py READ.npz GAMES(label elo se) [seed]: each reading against the games; noise of both taken into account."""
import sys,numpy as np
z=np.load(sys.argv[1]); B,se,H1,H2,nm,rd=[z[k] for k in ('B','se','H1','H2','nm','rd')]; G={l.split()[0]:(float(l.split()[1]),float(l.split()[2])) for l in open(sys.argv[2])}
g=np.array([G[n][0] for n in nm]); sg=np.array([G[n][1] for n in nm]); rk=lambda v:np.argsort(np.argsort(v)); r=np.random.default_rng(1); N=len(nm)
relg=1-(sg**2).mean()/g.var(ddof=1); print(N,'rules; games sd %.2f, noise %.2f, they agree with themselves at %.2f'%(g.std(ddof=1),np.sqrt((sg**2).mean()),relg))
bs=[r.integers(0,N,N) for _ in range(4000)]; c=lambda x,i:np.corrcoef(x[i],g[i])[0,1]; R={}
for k,n in enumerate(rd):
    b=B[:,k]
    if b.std()==0: continue
    R[k]=np.array([c(b,i) for i in bs]); relb=1-(se[:,k]**2).mean()/b.var(ddof=1); sl=np.polyfit(b,g,1)[0]
    print('%-22s r %+.2f [%+.2f, %+.2f] rank %+.2f | itself %.2f, halves %.2f | free of noise %+.2f | spread %.2f noise %.2f slope %+.2f'%(n,c(b,slice(None)),*np.nanpercentile(R[k],[2.5,97.5]),np.corrcoef(rk(b),rk(g))[0,1],relb,np.corrcoef(H1[:,k],H2[:,k])[0,1],c(b,slice(None))/np.sqrt(max(.05,relb)*relg),b.std(ddof=1),np.sqrt((se[:,k]**2).mean()),sl))
for d in (5,6):
    if d in R and 0 in R: print('A above %-16s by %+.2f, in %.0f%% of the sets drawn anew; by 0.15 in %.0f%%'%(rd[d],c(B[:,0],slice(None))-c(B[:,d],slice(None)),100*np.mean(R[0]>R[d]),100*np.mean(R[0]>R[d]+.15)))
if '-v' in sys.argv:
    for i in np.argsort(g): print('%-26s games %+6.1f +/- %.1f   A %+6.1f +/- %.1f  B %+6.1f  depth %+.2f  same %+.3f'%(nm[i],g[i],1.96*sg[i],B[i,0],1.96*se[i,0],B[i,1],B[i,5],B[i,6]))
