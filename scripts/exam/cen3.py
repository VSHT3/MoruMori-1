import math,sys
from collections import defaultdict
wp=lambda c:100/(1+math.exp(-max(-1500,min(1500,c))/85))
W=['?','count','futility','history','see quiet','capt futility','see capture','full depth','1 ply less','2+ less']
F=defaultdict(lambda:[0,0.]);N=defaultdict(int);Q=defaultdict(int)
b=lambda d:'1' if d==1 else '2' if d==2 else '3-4' if d<5 else '5-7' if d<8 else '8+'
ex=[]
for l in open(sys.argv[1]):
    a=l.split()
    if a[0]=='N' or len(a)<20: continue
    st,lab,rare,dep,why,beta,v,sa,tr,cut,chk,ply,fate=map(int,a[1:14]); mv=a[14]; fen=' '.join(a[15:])
    d=b(dep); N[d]+=1
    loss=wp(lab)-wp(beta-.5) if lab>=beta else 0
    if loss>3:
        F[(d,fate)][0]+=1;F[(d,fate)][1]+=loss
        if fate in(1,2,3,4) : ex.append((loss,dep,W[fate],sa,tr,lab-beta,mv,fen))
for d in sorted(N):
    t=sum(F[(d,k)][1] for k in range(10)); c=sum(F[(d,k)][0] for k in range(10))
    print('depth',d,'n',N[d],'badly wrong %.1f%%'%(100*c/N[d]),'loss a node %.2f:'%(t/N[d]),', '.join('%s %.0f%%'%(W[k],100*F[(d,k)][1]/t) for k in sorted(range(10),key=lambda k:-F[(d,k)][1]) if F[(d,k)][0]))
import random; random.seed(1); ex.sort(reverse=True)
for x in random.sample(ex[:max(20,len(ex)//2)],min(18,len(ex))): print(x)
