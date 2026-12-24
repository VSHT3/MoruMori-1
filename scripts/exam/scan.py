import sys,glob,os,numpy as np
def wp(c): return 100/(1+np.exp(-np.clip(c,-1500,1500)/85))
Q=np.log([100,300,1000,3000])
def load(f):
    R=np.array([list(map(int,l.split())) for l in open(f) if len(l.split())==20],float)
    R=R[np.lexsort((R[:,1],R[:,0]))]
    e=(wp(R[:,4::2])-wp(R[:,2])[:,None]); return R[:,0].astype(int),e,R[:,5::2]
def curve(e2,n): return np.interp(Q,np.log(n.mean(0)),np.log(e2.mean(0)))
D=sys.argv[1]; r0,e0,n0=load(D+'/0base.txt'); G=r0%20
print('base',np.round(np.exp(curve(e0**2,n0)),1),'nodes',n0.mean(0).round(0))
out=[]
for f in glob.glob(D+'/*.txt'):
    if '0base' in f: continue
    r,e,n=load(f)
    if len(e)!=len(e0): print('?',f,len(e)); continue
    d=curve(e**2,n)-curve(e0**2,n0); a=curve(abs(e),n)-curve(abs(e0),n0)
    J=np.array([(curve(e[G!=g]**2,n[G!=g])-curve(e0[G!=g]**2,n0[G!=g])).mean() for g in range(20)]); se=np.sqrt(19/20*((J-J.mean())**2).sum())
    out.append((d.mean(),os.path.basename(f)[:-4],d,se,a.mean(),n.mean(0)[-1]/n0.mean(0)[-1]))
for m,nm,d,se,a,k in sorted(out): print('%-15s mse %+5.1f%% +/- %.1f   at 100..3000 %s   abs %+5.1f%%  nodes to 8 x%.2f'%(nm,100*m,196*se,np.round(100*d,1),100*a,k))
