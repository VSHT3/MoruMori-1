from tac import *
S=truth();L=np.load('lab_data/labels.npy');FL=np.zeros(20000,np.uint8)
for k in range(5):FL[k::5]=np.fromfile(f'lab_data/l{k}.flags',np.uint8)
kind=np.repeat([0,1,2],[4000,4000,12000]);ok=(L[:,0]!=32000)&(abs(L[:,1])<20000);q=ok&(L[:,2]==0)
M={'game':q&(kind==0),'beside':q&(kind==1),'tree':q&(kind==2),'tree noisy':ok&(kind==2)&(L[:,2]==1)}
for n in M:print(n,'something winnable for side to move: %.2f'%((FL[M[n]]&7)>0).mean(),' threatened: %.2f'%(((FL[M[n]]>>3)&7)>0).mean())
ST={n:(S[n][0],S[n][1],code(S[n][2],FL[M[n]]),S[n][3],S[n][4]) for n in S}
R=np.fromfile('lab_data/C.bin',dtype=np.uint8).reshape(-1,32);F=np.fromfile('lab_data/C.flags',np.uint8)
sib=(R[:,27]&8)>0;nz=(R[:,27]&2)>0
def mk(I):
    o=[records(R[I[i:i+500000]]) for i in range(0,len(I),500000)];D=[np.concatenate(x) for x in zip(*o)];D[2]=code(D[2],F[I]);return D
allI=np.where(~nz|sib)[0][:1535121];qI=np.where(~nz)[0][:1200000];DA=mk(allI);DQ=mk(qI)
if __name__=='__main__':
  for seed in (0,1):
    m=trainT(DA,128,8,seed,TNet);report(m,ST,'all + tactical heads s%d'%seed);torch.save(m.state_dict(),f'lab_data/T{seed}.pt')
  m=trainT(DQ,128,8,0,TNet);report(m,ST,'quiet + tactical heads')
