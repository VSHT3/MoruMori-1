import json,numpy as np
D=np.load('played.npz'); Q=json.load(open('played.json')); have=lambda k:k+'|T' in D.files; g=np.load('ev-strong.npz')['g']; T={k[:-2]:D[k].astype(float) for k in D.files if k.endswith('|T')}; Rr={k[:-2]:D[k].astype(float) for k in D.files if k.endswith('|R')}
Q=[q for q in Q if q[0] in T and q[1] in T]; tgt='h9-h5 h3-h5 h3-rv768-q h7lt-h7 h7big-h7 h7l0-h7 h7sum-h7 h7summ-h7sum h1-rv768-q r1-r0 r2-r0 f1-f0 jp-headL-rv768-q rv768-q-headmap2-rv768-q rv768-q-headk110-rv768-q rv768-q-headce-rv768-q o768s-rv768-q council-arm4-council-arm0 council-arm3-council-arm0 h7wr-h7'.split()
A=np.array([[1e5*((T[b]-Rr[b]).mean()-(T[a]-Rr[a]).mean()),1e5*(Rr[b].mean()-Rr[a].mean()),e,m/1.96] for a,b,e,m in Q]); nm=[(a+'-'+b).replace('res-','') for a,b,_,_ in Q]
def reg(q,t):
    X,y,s=A[q][:,:2],A[q][:,2],A[q][:,3]; w=1/(s*s+16+25); H=np.linalg.inv((X*w[:,None]).T@X); c=H@((X*w[:,None]).T@y); r=y-X@c; k=max(1,(w*r*r).sum()/(len(y)-2)); se=np.sqrt(np.diag(H)*k); one=[(w*X[:,i]*y).sum()/(w*X[:,i]**2).sum() for i in (0,1)]
    print('%-34s %2d pairs: Elo a unit, size by kind %+.3f +/- %.3f, everything else %+.3f +/- %.3f | each alone %+.3f %+.3f | mean change: kind %+.1f, rest %+.1f, Elo %+.1f'%(t,len(y),c[0],1.96*se[0],c[1],1.96*se[1],*one,X[:,0].mean(),X[:,1].mean(),y.mean()))
al=np.ones(len(Q),bool); f=np.array([n.startswith('hl-') for n in nm]); rl=np.array([n.startswith('rl-') for n in nm]); tg=np.array([n in tgt for n in nm]); near=abs(A[:,2])<=25
for q,t in ((al,'all'),(al&near,'within 25 Elo'),(f,'small form'),(rl,'tonight, RecipeLead'),(~f&~rl,'large nets'),(tg,'only the target changed'),(~tg,'the others')): reg(q,t)
print('pairs whose size by kind changed most'); o=np.argsort(-abs(A[:,0]))
for i in o[:22]: print('  %-34s size by kind %+6.1f, rest %+6.1f -> played %+.1f +/- %.1f'%(nm[i],A[i,0],A[i,1],A[i,2],1.96*A[i,3]))
