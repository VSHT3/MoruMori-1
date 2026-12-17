from f1 import *
D=np.load('D_AB_q30.npy'); z=np.load('samp.npz'); tr=[z[f't{i}'] for i in range(5)]; ho=[z[f'h{i}'] for i in range(5)]
ft=np.zeros((20000,64),np.int8)
for j in range(5): ft[j::5]=np.fromfile(f'l{j}.feat',np.int8).reshape(-1,64)
np.save('ft.npy',ft); yt=sg(L_[:,1]/400); AA=M_['game']|M_['beside']|M_['tree']; sc=np.arange(.8,1.6,.02); PH=P0+400*(HH*D[KEY].astype(np.float32)).sum(1)
def tl(P): bb=sc[np.argmin([np.mean((sg(P[AA]*t/400)-yt[AA])**2) for t in sc])]; return ' '.join('%s %.1f'%(n,np.mean((sg(P[M_[n]]*bb/400)-yt[M_[n]])**2)*1e4) for n in M_)+' x%.2f'%bb
def fitF(base,cols,lam):
    cols=np.asarray(cols,dtype=int); C=np.concatenate([cols,64+cols,[128,129]]); X=F2(tr[2],tr[3])[:,C]; y=sg(tr[4]/400); q=sg(tr[base]); w=q*(1-q); XW=X*w[:,None].astype(np.float32)
    d=np.linalg.solve((XW.T@XW).astype(float)+lam*np.eye(len(C)),(XW.T@(y-q).astype(np.float32)).astype(float)); Xh=F2(ho[2],ho[3])[:,C]; yh=sg(ho[4]/400)
    return d,np.mean((sg(ho[base]+Xh@d)-yh)**2)*1e4,tl((P0 if base==0 else PH)+400*(F2(ft,Z['b'])[:,C]@d))
yh=sg(ho[4]/400)
print('held-out 0.2.6 %.2f | heads %.2f'%(np.mean((sg(ho[0])-yh)**2)*1e4,np.mean((sg(ho[1])-yh)**2)*1e4)); print('  truth 0.2.6',tl(P0)); print('  truth heads',tl(PH))
for base,n in ((0,'0.2.6'),(1,'heads')):
    _,h,t=fitF(base,[],1); print(n,'+ phase bias only: held-out %.2f | %s'%(h,t))
    for lam in (.1,3): _,h,t=fitF(base,range(64),lam); print(n,'+ all facts lam',lam,': held-out %.2f | %s'%(h,t))
# greedy choice of facts on top of the heads (mirrored pairs)
have=[]
for step in range(9):
    best=min(((fitF(1,have+[j,j+32],.3)[1],j) for j in range(32) if j not in have)); have+=[best[1],best[1]+32]; print('+',NAMES[best[1]],'held-out %.2f'%best[0],flush=True)
