import json,sys,math,statistics as st
rows=[x for f in sys.argv[1:] for l in open(f) if l[0]=='[' for x in json.loads(l)]; vs=list(rows[0][1]); 
vs=[v for v in ['B','A','H1','H2','P42','P42n','H2one','P42one'] if v in vs]+[v for v in vs if v not in ['B','A','H1','H2','P42','P42n','H2one','P42one']]
def trim(r):
    r=sorted(r); k=len(r)//5; t=r[k:len(r)-k] or r; return sum(t)/len(t),1.96*st.pstdev(t)/math.sqrt(max(1,len(t)-1))
for f in ['r28','r24','r21','r12','all']:
    R=[r for g,r in rows if f in (g,'all')]; one=all(len({r[v][1] for v in vs})==1 for r in R); print('##',f,len(R),'same tree' if one else 'DIFFERENT')
    for v in vs:
        n=len(R[0][v][0]); m,e=trim([math.log(r[v][0][0]/r[vs[0]][0][0]) for r in R])
        print(f'{v:8s} {100*m:+6.2f} +/- {100*e:.2f}%  ',' '.join('%.4g'%st.median(r[v][0][i] for r in R) for i in range(n)))
