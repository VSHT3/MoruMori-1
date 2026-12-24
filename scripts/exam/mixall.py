import sys,math,numpy as np
# files: name.levers name.txt pairs; first level listed in REF is the default
REF=dict(kv.split('=') for kv in sys.argv[1].split(',')) if sys.argv[1]!='-' else {}
rows=[];cols={}
for nm in sys.argv[2:]:
    lv=[(s.split('=')[0],s.split('=')[1].split(',')) for s in open(nm+'.levers').read().strip().split(';') if s]
    for l in open(nm+'.txt'):
        a=l.strip().split('|')
        if len(a)!=3: continue
        r={}
        for side,sg in ((a[0],1),(a[1],-1)):
            for (n,L),v in zip(lv,side.split(',')):
                if len(L)<2: continue
                ref=REF.get(n,L[0])
                if v!=ref: k=(n,v); cols.setdefault(k,len(cols)); r[cols[k]]=r.get(cols[k],0)+sg
        rows.append((r,(int(a[2])-2)/4*695))
X=np.zeros((len(rows),len(cols)));y=np.array([r[1] for r in rows])
for i,(r,_) in enumerate(rows):
    for c,v in r.items(): X[i,c]=v
G=X.T@X+1e-6*np.eye(X.shape[1]);b=np.linalg.solve(G,X.T@y);s2=((y-X@b)**2).sum()/(len(y)-X.shape[1]);se=np.sqrt(np.diag(np.linalg.inv(G))*s2)
print(len(y),'pairs')
for k in sorted(cols,key=lambda k:-b[cols[k]]/se[cols[k]]): c=cols[k]; print('%-16s %6s against %-6s %+6.1f +/- %4.1f'%(k[0],k[1],REF.get(k[0],'first'),b[c],1.96*se[c]))
