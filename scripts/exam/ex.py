import sys,numpy as np
def wp(c): return 100/(1+np.exp(-np.clip(c,-1500,1500)/85))
base=None
for f in sys.argv[1:]:
    R=np.array([list(map(int,l.split())) for l in open(f) if len(l.split())==22],float)
    R=R[np.lexsort((R[:,1],R[:,0]))]
    y=wp(R[:,2]);S=wp(R[:,4::2]);N=R[:,5::2]
    e=(S-y[:,None]);m=(e**2).mean(0);nn=N.mean(0)
    print(f,len(R));print('  mse  ',' '.join('%7.1f'%x for x in m));print('  bias ',' '.join('%7.2f'%x for x in e.mean(0)));print('  over20',' '.join('%6.2f'%x for x in 100*(e>20).mean(0)));print('  undr20',' '.join('%6.2f'%x for x in 100*(e<-20).mean(0)));print('  nodes',' '.join('%7.0f'%x for x in nn))
    q=[30,100,300,1000,3000]
    v=np.exp(np.interp(np.log(q),np.log(nn),np.log(m)))
    if base is None: base=v
    print('  mse at',q,v.round(1),'against first',((v/base-1)*100).round(1),'%')
