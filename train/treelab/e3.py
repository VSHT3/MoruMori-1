import numpy as np,netio
L=np.zeros((20000,3),int)
for k in range(5): L[k::5]=np.loadtxt(f'lab_data/l{k}.out',dtype=int)
np.save('lab_data/labels.npy',L)
kind=np.repeat([0,1,2],[4000,4000,12000]);raw,deep,noisy=L.T
sg=lambda x:1/(1+np.exp(-np.clip(x,-3000,3000)/400.))
t=np.load('lab_data/tidx.npy');hd,_=netio.tree('lab_data/tree.bin');H=hd[t];ply=np.full(20000,-1);ply[8000:]=H[:,3];dep=np.full(20000,-1);dep[8000:]=H[:,7]
def show(n,M):
    e=sg(raw[M])-sg(deep[M]);m=M&(abs(deep)<600);c=abs(raw-deep)[m]
    b=np.polyfit(sg(raw[M])-.5,sg(deep[M])-.5,1)
    rng=np.random.default_rng(0);bs=[np.mean(rng.choice(e**2,len(e)))*1e4 for _ in range(200)]
    print(f'{n:26s} n={M.sum():5d} loss {np.mean(e**2)*1e4:6.1f} +/- {2*np.std(bs):4.1f}   |err| median {np.median(c):4.0f} p90 {np.percentile(c,90):4.0f} cp, |deep|>600: {(abs(deep[M])>=600).mean():.2f}')
ok=(raw!=32000)&(abs(deep)<20000);q=ok&(noisy==0)
for nm,s in (('game',kind==0),('one step beside',kind==1),('search tree',kind==2)):
    show(nm+', quiet',s&q);
print('tree: best move is a capture/promo', noisy[(kind==2)&ok].mean().round(3))
show('tree, noisy best',(kind==2)&ok&(noisy==1))
for a,z in ((0,6),(6,10),(10,14),(14,20),(20,99)): show(f'tree quiet, ply {a}-{z}',(kind==2)&q&(ply>=a)&(ply<z))
show('tree quiet, qsearch',(kind==2)&q&(dep==0));show('tree quiet, main search',(kind==2)&q&(dep>0))
# matched on how decided the position is
for a,z in ((0,100),(100,250),(250,600)):
    for nm,k in (('game',0),('beside',1),('tree',2)): show(f'|deep| {a}-{z} {nm}',(kind==k)&q&(abs(deep)>=a)&(abs(deep)<z))
