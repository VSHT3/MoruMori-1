"""fit8.py: the arm's sizes from leaves under SELF-PLAY roots only; the two sets under match roots check them"""
exec(open('cure.py').read()); import pickle; W=pickle.load(open('W.pkl','rb')); src=open('fit7.py').read(); exec(src[src.index("def tell2"):src.index("for lam in")]); F=eval(open('fields.txt').read()); L_=lambda f:{k:v for k,v in np.load(f).items()}; A,B,C_=L_('fit.npz'),L_('fitb.npz'),L_('fits.npz'); print(len(C_['y']),'leaves under self-play roots')
for k in ('entries','held','w7'): print('on the self-play leaves:',k,tell2(C_,W[k]),flush=True)
for lam in (10,30,100):
    w=fitk(C_['L'],C_['X'],C_['y'],lam=lam); print('self-play sizes, penalty',lam,'| on set one',tell2(A,w),'| on set two',tell2(B,w),flush=True)
w=fitk(C_['L'],C_['X'],C_['y'],lam=30); W['self']=w; pickle.dump(W,open('W.pkl','wb')); M=np.zeros((14,10))
for i in range(14): M[i,:SZ[i]]=w[off[i]:off[i]+SZ[i]]
open('W8.txt','w').writelines(' '.join('%.6f'%x for x in r)+'\n' for r in M); print('likeness of the two fits (entries, by share of rows) %.2f'%np.corrcoef(C_['X']@w,C_['X']@W['w7'])[0,1])
src2=src[src.index("al=[]; X="):].replace("np.r_[A['X'],B['X']]","np.r_[A['X'],B['X'],C_['X']]").replace("np.r_[A['L'],B['L']]","np.r_[A['L'],B['L'],C_['L']]").replace("np.r_[A['y'],B['y']]","np.r_[A['y'],B['y'],C_['y']]").replace("np.r_[A['g'],B['g']+10**6]","np.r_[A['g'],B['g']+10**6,C_['g']+10**7]").replace("np.r_[A['lot'],B['lot']]","np.r_[A['lot'],B['lot'],C_['lot']]").replace("w7[k]","w[k]"); exec(src2)
