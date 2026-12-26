"""srv.py SECONDS SEEDS variant...: on a lane host; every CPU busy, each with builds in turns; CPU time a node (perf cycles if PERF=1), start-up off"""
import os,re,sys,time,random,subprocess,json,zlib,statistics as st,resource
from multiprocessing import Pool
secs,seeds=float(sys.argv[1]),int(sys.argv[2]); vs=sys.argv[3:]; files=['r28','r24','r21','r12']; perf=os.environ.get('PERF')
ev='cycles:u,instructions:u,l2d_cache_refill:u,l1d_tlb_refill:u,l2d_tlb_refill:u,stall_backend_mem:u' if perf else ''
scr={f:open(f+'.uci').read() for f in files}; idle='setoption name Hash value 64\nisready\nquit\n'
def run(v,k,inp):
    c=['./'+f'{v}@{k}']
    if perf: c=['sudo','-n','perf','stat','-x,','-e',ev,'-o',f'/tmp/ns.{os.getpid()}']+c
    a=resource.getrusage(resource.RUSAGE_CHILDREN); r=subprocess.run(c,input=inp,capture_output=True,text=True); b=resource.getrusage(resource.RUSAGE_CHILDREN)
    x=[b.ru_utime-a.ru_utime+b.ru_stime-a.ru_stime]
    if perf: x=[float(l.split(',')[0]) if l[0].isdigit() else 0 for l in open(f'/tmp/ns.{os.getpid()}') if ',' in l]+x
    n=last=0; s=[]
    for l in r.stdout.splitlines():
        if l.startswith('bestmove'): n+=last; s.append(l)
        m=re.search(r' nodes (\d+)',l); last=int(m[1]) if m else last
    return n,x,zlib.crc32('\n'.join(s).encode())
def lane(cpu):
    os.sched_setaffinity(0,{cpu}); os.nice(int(os.environ.get('NICE','0'))); random.seed(cpu+int(time.time())); end=time.time()+secs; out=[]; i=cpu
    base={v:[st.median(c) for c in zip(*(run(v,k%seeds+1,idle)[1] for k in range(3)))] for v in vs}
    while time.time()<end:
        f=files[i%4]; i+=1; o=vs[:]; random.shuffle(o); r={}
        for v in o: n,x,g=run(v,(i//4+cpu)%seeds+1,scr[f]); r[v]=([(p-q)/n for p,q in zip(x,base[v])],g)
        out.append((f,r))
    return out
if __name__=='__main__':
    with Pool(os.cpu_count()) as p: rows=[x for l in p.map(lane,range(os.cpu_count()),1) for x in l]
    print(json.dumps(rows))
