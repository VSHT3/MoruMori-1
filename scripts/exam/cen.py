import math,sys
from collections import defaultdict
wp=lambda c:100/(1+math.exp(-max(-1500,min(1500,c))/85))
W={2:'hash',3:'reverse futility',4:'hash far',5:'razor',6:'null',7:'probcut',8:'multicut',9:'first move cuts',10:'later move cuts',11:'fails, all searched',12:'fails, moves left out',13:'stand pat',14:'capture cuts',15:'quiesc. fails'}
N=defaultdict(int);D=defaultdict(lambda:[0,0,0,0,0.]);F=defaultdict(lambda:[0,0,0,0.])
b=lambda d:'0' if d==0 else '1' if d==1 else '2' if d==2 else '3-4' if d<5 else '5-7' if d<8 else '8-11' if d<12 else '12+'
for l in open(sys.argv[1]):
    a=l.split()
    if a[0]=='N': N[(int(a[1]),b(int(a[2])))]+=int(a[3]);continue
    if len(a)<19: continue
    st,lab,rare,dep,why,beta,v,sa,tr,cut,chk=map(int,a[1:12])
    high=v>=beta
    wrong=(lab<beta) if high else (lab>=beta)
    loss=abs(wp(lab)-wp(beta-.5)) if wrong else 0
    d=D[(why,b(dep))]; w=1; d[0]+=w; d[1]+=wrong; d[2]+=loss>5; d[3]+=loss>15; d[4]+=loss
    if why in(11,12,10,9):
        s='chk' if chk else 'eval<-100' if sa<-100 else 'eval -100..-20' if sa<-20 else 'eval -20..0' if sa<=0 else 'eval above'
        f=F[(why,b(dep),s)]; f[0]+=1;f[1]+=wrong;f[2]+=loss>15;f[3]+=loss
tot=sum(N.values())
print('%-24s %-5s %7s %6s %7s %7s %7s %7s %8s'%('end','depth','share%','n','wrong%','>5%','>15%','loss','harm'))
for k in sorted(D):
    n,wr,l5,l15,ls=D[k]
    if n<40: continue
    sh=100*N[k]/tot; print('%-24s %-5s %7.2f %6d %7.1f %7.1f %7.1f %7.2f %8.3f'%(W[k[0]],k[1],sh,n,100*wr/n,100*l5/n,100*l15/n,ls/n,sh*ls/n))
print()
for k in sorted(F):
    n,wr,l,ls=F[k]
    if n>=60: print('%-24s %-5s %-16s %6d wrong %5.1f  >15 %5.1f  loss %5.2f'%(W[k[0]],k[1],k[2],n,100*wr/n,100*l/n,ls/n))
