from tr import *
import tr
S=truth();n=1200000
A=load(['lab_data/A.bin'],n)
def loadall(p,quiet):
    R=np.fromfile(p,dtype=np.uint8);R=R[:len(R)//32*32].reshape(-1,32)
    if quiet:R=R[(R[:,27]&2)==0]
    return R
R=loadall('lab_data/C.bin',False);sib=(R[:,27]&8)>0;nz=(R[:,27]&2)>0
print('C',len(R),'tree share',sib.mean().round(3),'tree noisy',nz[sib].mean().round(3),'game noisy',nz[~sib].mean().round(3),flush=True)
def mk(Rs):
    o=[records(Rs[i:i+500000]) for i in range(0,len(Rs),500000)];return [np.concatenate(x) for x in zip(*o)]
rng=np.random.default_rng(1)
q=mk(R[~nz][:n]);al=R[~nz|sib];al=mk(al[:n+ (nz&sib).sum()][:]);print('quiet',len(q[0]),'with noisy tree',len(al[0]),flush=True)
for seed in (0,1):
    for nm,D in (('C quiet only',q),('C + captures pending',al)):
        m=train(D,128,8,seed);report(m,S,nm+' s%d'%seed);torch.save(m.state_dict(),f'lab_data/C{"q" if D is q else "n"}{seed}.pt')
