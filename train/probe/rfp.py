from lib import *
A=[load([f't{i}.rec'],2) for i in range(4)]; tr=np.concatenate(A[:3]); ho=A[3]
def ev(d): return np.where(d<=3,64,np.where(d<=6,16,np.where(d<=9,6,2))).astype(float)
names=['improving','nott','cut','ttpv','ttnoisy','ttbeta','ttalpha','ttdeep','worse','improving4','volatile','corrbig','corrup','pcapt','plate','preduced','endgame','opening','noqueens','ours_hit','theirs_hit','extended','deep','winning']
K=[0,10,20,40,60,90,130,200,300]
def X(a,names):
    m=np.minimum(a['margin'],600).astype(np.float32)/100; d=a['depth'].astype(int); B=[np.ones(len(a),np.float32)]+[np.maximum(m-k/100,0) for k in K]+[((d==k) if k<12 else d>=12).astype(np.float32) for k in range(2,13)]
    return np.concatenate([np.stack(B,1),facts(a,names)],1).astype(np.float32)
err=lambda a:(a['flags']&2)==0
def curve(tag,score,a):
    """cut where score is smallest; read off at given amounts of nodes saved"""
    d=a['depth'].astype(int); w=ev(d); n=a['nf'].astype(float); e=err(a); now=(a['margin']>=71*(d-facts(a,['improving'])[:,0]))&(d<=8)
    base=(w*n)[now].sum(); size=np.array([n[d==k].mean() if (d==k).any() else 0 for k in range(16)])[d]
    o=np.argsort(score); cn=np.cumsum((w*n)[o]); ce=np.cumsum((w*e)[o]); cs=np.cumsum((w*e*size)[o]); s=f'{tag:34s}'
    for f in (1,1.2,1.4,1.7):
        i=min(np.searchsorted(cn,f*base),len(cn)-1); s+=f' | x{f}: {100*ce[i]/(w*e)[now].sum():4.0f}% {100*cs[i]/(w*e*size)[now].sum():4.0f}%'
    print(s)
print('wrong cuts (plain, weighted by tree size) as % of the present rule, at a multiple of the nodes it saves')
d=ho['depth'].astype(float); m=ho['margin'].astype(float); imp=facts(ho,['improving'])[:,0]
curve('present shape',-(m+35)/np.maximum(d-imp+.5,.3),ho); curve('flat',-m,ho); curve('flat, improving -65',-(m+65*imp),ho)
for lab,nm in (('fit: margin, depth',[]),('fit: + improving',['improving']),('fit: + improving, hash move',['improving','nott']),('fit: all facts',names)):
    b,s=fit(X(tr,nm),err(tr)); z=X(ho,nm)@b.astype(np.float32); curve(lab,z,ho)
    nd=np.clip(tr['nf'],1,20000).astype(np.float32); XT=X(tr,nm); l0=np.linalg.lstsq((XT.T@XT).astype(float)+np.eye(XT.shape[1]),(XT.T@np.log(nd)).astype(float),rcond=None)[0]; bn,_=fit(XT,nd,link='poisson',start=l0); curve('    per node saved',np.logaddexp(0,z)-np.log1p(np.exp(-z))*0-(X(ho,nm)@bn.astype(np.float32)),ho)
sl=sum(b[1+i] for i,k in enumerate(K) if k<70); print('slope at 70 cp: %.2f per 100 cp; fact shifts of the margin in cp:'%sl); j0=len(b)-len(names)
print(' '.join(f'{n} {-100*b[j0+i]/sl:+.0f}±{200*s[j0+i]/abs(sl):.0f}' for i,n in sorted(enumerate(names),key=lambda t:-abs(b[j0+t[0]]))))
print('depth shifts:',' '.join(f'd{k} {-100*b[1+len(K)+k-2]/sl:+.0f}' for k in range(2,13)))
