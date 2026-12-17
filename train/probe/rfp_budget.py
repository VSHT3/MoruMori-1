import io,os,contextlib
with contextlib.redirect_stdout(io.StringIO()):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'rfp.py')).read().split("print('wrong cuts")[0])
al=np.concatenate([tr,ho]); sets={'all 14':['ttalpha','cut','nott','plate','corrup','preduced','improving','ttnoisy','opening','ttbeta','ttpv','ttdeep','extended','corrbig'],
 'hash, cut, improving':['ttalpha','ttbeta','cut','nott','ttnoisy','improving','ttpv','ttdeep'],'improving only':['improving']}
def get(a): d=a['depth'].astype(int); return d,ev(d),a['nf'].astype(float),err(a),a['margin'].astype(float),facts(a,['improving'])[:,0]
def within(nm,lo=1,hi=8,show=True):
    """shifts from a fit on depths lo..hi; then, depth by depth, the base that saves as many nodes as today"""
    q=(tr['depth']>=max(lo,1))&(tr['depth']<=12); t=tr[q]; b,s=fit(X(t,nm),err(t)); sl=sum(b[1+i] for i,k in enumerate(K) if k<200)
    sh=np.array([-100*b[len(b)-len(nm)+i]/sl for i in range(len(nm))]); d,w,n,e,m,imp=get(ho); z=m-facts(ho,nm)@sh; now=(m>=71*(d-imp))&(d<=8); out=[]; W0=W1=N1=0
    for k in range(lo,hi+1):
        q=d==k; target=(n*now)[q].sum(); o=np.argsort(-z[q]); zz=z[q][o]; i=min(np.searchsorted(np.cumsum(n[q][o]),target),q.sum()-1); base=zz[i]; c=q&(z>=base)&(m>0); out.append((k,round(float(base)),e[now&q].sum(),e[c].sum())); W0+=w[q][0]*e[now&q].sum()*k; W1+=w[q][0]*e[c].sum()*k
    if show: print(' shifts',{a:round(float(v)) for a,v in zip(nm,sh)}); print('  depth: base (wrong now -> wrong then)',' '.join(f'd{k}:{b} ({x}->{y})' for k,b,x,y in out),f' weighted {100*W1/W0:.0f}%')
for k,v in sets.items(): print(k); within(v); within(v,lo=2)
