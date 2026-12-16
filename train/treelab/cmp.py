import numpy as np
L=np.load('lab_data/labels.npy');idx=np.concatenate([np.arange(20000)[k::5] for k in range(5)])
kind=np.repeat([0,1,2],[4000,4000,12000]);ok=(L[:,0]!=32000)&(abs(L[:,1])<20000);q=ok&(L[:,2]==0);y=1/(1+np.exp(-L[:,1]/400.))
M={'game':q&(kind==0),'beside':q&(kind==1),'tree':q&(kind==2),'tree noisy':ok&(kind==2)&(L[:,2]==1)};sg=lambda x:1/(1+np.exp(-x/400.))
for n,f in (('0.2.6','base_bin'),('refit control','build_ctrl_release_MoruMori-1'),('tactical heads','build_tact_release_MoruMori-1')):
    e=np.zeros(20000);e[idx]=np.loadtxt(f'lab_data/ev_{f}.txt');s=np.arange(.6,1.8,.02);A=M['game']|M['beside']|M['tree'];b=s[np.argmin([np.mean((sg(e[A]*t)-y[A])**2) for t in s])]
    g=M['game']&(abs(L[:,1])<600);print(f'{n:15s}'+''.join(f' | {m} {np.mean((sg(e[M[m]]*b)-y[M[m]])**2)*1e4:6.1f}' for m in M),f'| best size x{b:.2f}, spread {e[g].std():.0f} cp')
