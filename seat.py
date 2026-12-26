"""seat.py SECONDS variant...: every CPU busy, each plays the seats of whole games with all builds in turns; CPU time a node, paired by game against the first"""
import os,re,sys,time,random,subprocess,zlib,json,math,statistics as st,resource
from multiprocessing import Pool
secs=float(sys.argv[1]); vs=sys.argv[2:]; G=sorted(os.listdir('g'))
def run(v,k,inp):
    a=resource.getrusage(resource.RUSAGE_CHILDREN); r=subprocess.run([f'bin/{v}@{k%4+1}'],input=inp,capture_output=True,text=True); b=resource.getrusage(resource.RUSAGE_CHILDREN)
    t=last=0; s=[]
    for l in r.stdout.splitlines():
        if l.startswith('bestmove'): t+=last; last=0; s.append(l)
        m=re.search(r' nodes (\d+)',l); last=int(m[1]) if m else last
    return b.ru_utime-a.ru_utime+b.ru_stime-a.ru_stime,t,zlib.crc32('\n'.join(s).encode())
def lane(cpu):
    os.sched_setaffinity(0,{cpu}); rnd=random.Random(int(os.environ.get('SEED','0'))*64+cpu); end=time.time()+secs; out=[]; i=0; order=list(range(len(G))); random.Random(int(os.environ.get('SEED','0'))).shuffle(order); N=os.cpu_count()
    while time.time()<end:
        g=order[(cpu+i*N)%len(G)]; o=vs[:]; rnd.shuffle(o); inp=open('g/'+G[g]).read(); out.append((g,{v:run(v,i+cpu,inp) for v in o})); i+=1
    return out
def show(R):
    print(f'{len(R)} games, {sum(r[vs[0]][1] for _,r in R)/1e6:.0f}M nodes a build')
    base=vs[0]
    for v in vs:
        same=all(r[v][2]==r[base][2] for _,r in R); q=sum(r[v][0] for _,r in R)/sum(r[v][1] for _,r in R); b=sum(r[base][0] for _,r in R)/sum(r[base][1] for _,r in R)
        l=[]
        for j in range(300):
            s=random.Random(j).choices(R,k=len(R)); l.append(sum(r[v][0] for _,r in s)/sum(r[v][1] for _,r in s)/(sum(r[base][0] for _,r in s)/sum(r[base][1] for _,r in s))-1)
        d=sorted(math.log(r[v][0]/r[v][1]/(r[base][0]/r[base][1])) for _,r in R); k=len(d)//5; m=d[k:len(d)-k] or d
        print(f'{v:12s} {1e9*q:7.1f} ns  {100*(q/b-1):+6.2f} +/- {196*st.pstdev(l):.2f}%   middle {100*sum(m)/len(m):+6.2f} +/- {196*st.pstdev(m)/math.sqrt(max(1,len(m)-1)):.2f}%  ',(f'like {base}' if same else 'own tree'))
if __name__=='__main__':
    N=os.cpu_count()
    with Pool(N) as p: R=[x for l in p.map(lane,range(N),1) for x in l]
    json.dump(R,open(f'rows.json','w')); show(R)
