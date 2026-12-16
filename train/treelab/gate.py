import numpy as np
rows=[l.rstrip('\n').split('|') for l in open('gate.txt')]
k=np.array([int(r[0]) for r in rows]);d=np.array([int(r[1]) for r in rows])
a=np.array([int(r[2]) for r in rows]);b=np.array([int(r[3]) for r in rows])
raw=np.array([int(r[4]) for r in rows]);co=np.array([int(r[5]) for r in rows])
big=np.loadtxt('big.txt',dtype=int);ch=np.loadtxt('cheap.txt',dtype=int)
print('evals',len(k)*37,'of 5295804 nodes; qs share',k.mean().round(3),'null window',(b-a==1).mean().round(3))
print('big==logged raw',(big==raw).mean().round(4))
s=(big@ch)/(ch@ch);print('scale',round(s,3));c=ch*s
m=np.abs(big)<600;e=(c-big)[m];print('cheap-vs-big |err| median/p90',np.median(abs(e)),np.percentile(abs(e),90),'corr',np.corrcoef(c,big)[0,1].round(4))
for q in (25,50,75,90):print('dist to beta p%d'%q,np.percentile(abs(co-b),q))
nw=(b-a==1)
for name,M in(('qs',(k==1)&nw),('main',(k==0)&nw),('all',nw)):
  print(name,M.sum())
  for T in(50,100,150,200,300,400):
    g=M&(abs(c-b)>T)
    flip=((c>=b)!=(big>=b))&g
    print('  T',T,'skip %.3f'%(g.sum()/M.sum()),'wrong side of beta: %.4f of skipped'%(flip.sum()/max(1,g.sum())))
print('--- simulated better cheap net (error scaled by f)')
for f in (1.0,0.7,0.5):
  c2=big+f*(c-big)
  for T in (75,100,150):
    g=nw&(abs(c2-b)>T);flip=((c2>=b)!=(big>=b))&g
    print(f'f {f} T {T} skip {g.sum()/nw.sum():.3f} wrong side {flip.sum()/g.sum():.4f}')
