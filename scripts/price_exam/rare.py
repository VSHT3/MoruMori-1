"""rare.py WEIGHTS OUT JUDGED RUN... : every move that was ever the final choice (50,000 nodes) in a position where not all agree, and is not judged yet; dearest first"""
import sys,collections
W={l.split()[0]:float(l.split()[1]) for l in open(sys.argv[1])}; J={l.split('\t')[0] for l in open(sys.argv[3])}; M=collections.defaultdict(collections.Counter)
for f in sys.argv[4:]:
    for l in open(f):
        a=l.rstrip('\n').split('\t')
        if len(a)!=4 or a[0].split('.')[0] not in W: continue
        I=[x.split(':') for x in a[3].split()]
        if int(a[0].split('.')[1])>=0: M[a[0]][a[2]]+=1
        if I and int(I[-1][1])>51000:
            q=[x for x in I if int(x[1])<=50000]
            if q: M[a[0]][q[-1][3]]+=1
L=[(W[p.split('.')[0]]*x,p+'|'+m) for p,c in M.items() if len(c)>1 for m,x in c.items() if p+'|'+m not in J]; L.sort(reverse=True)
open(sys.argv[2],'w').writelines(k+'\n' for _,k in L); t=sum(sum(c.values()) for c in M.values()); print(len(M),'positions',sum(len(c)>1 for c in M.values()),'contested;',len(L),'children to do, share of choices %.4f'%(sum(c[k.split('|')[1]] for _,k in L for c in [M[k.split('|')[0]]])/t))
