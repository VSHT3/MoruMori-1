from lib import *
P=[load([f'q{i}.rec'],3) for i in range(4)]; tr=np.concatenate([p[::4] for p in P[:3]]); ho=P[3][::2]
def ev(d): return np.where(d<=3,64,np.where(d<=6,16,np.where(d<=9,6,2))).astype(float)
names=['improving','worse','ttpv','cut','pv','evasion','nott','ttnoisy','ttdeep','ttbeta','ttalpha','volatile','corrbig','corrup','pcapt','plate','preduced','endgame','opening','noqueens','ours_hit','theirs_hit','improving4','losing','winning','above','pawn','king','queen','advanced','into','escape','recapture','again','back','killer','near','histgood','histbad','early','late','sibdown','sibup','busy','loses','fresh','firstbig']
def X(a,nm,full=True):
    d=a['depth'].astype(int); ld=np.log(d).astype(np.float32); lt=np.log(np.maximum(a['tried'],1)).astype(np.float32); g=np.clip(a['margin'],-600,600).astype(np.float32)/100; h=np.clip(a['hist'],-32000,32000).astype(np.float32)/8192
    ex=((a['flags']>>5)&1).astype(np.float32); chk=(a['spare'][:,0]>0).astype(np.float32)
    c=[np.ones(len(a),np.float32)]+[(d==k).astype(np.float32) for k in range(2,13)]+[(d>=13).astype(np.float32),lt,lt*lt/4,lt*ld,g,np.minimum(g,0),np.maximum(g-1,0),np.minimum(g+2,0),g*ld,np.minimum(g,0)*ld,h,h*ld,np.minimum(h,0),np.maximum(h-1,0),h*lt,ex,ex*ld]
    return np.concatenate([np.stack(c,1).astype(np.float32),facts(a,nm)],1)
CN=['1']+[f'd{k}' for k in range(2,14)]+'lt lt2 ltld gap gapneg gap1 gap-2 gapld gapnegld hist histld histneg hist1 histlt exch exchld'.split()
hit=lambda a:(a['flags']&2)>0
def eval_rule(tag,score,a):
    """visit moves from the best score down; per depth keep as many nodes as now; report the successes kept"""
    d=a['depth'].astype(int); n=a['nf'].astype(float); h=hit(a); keep=(a['flags']>>2)==0; w=ev(d); s=f'{tag:30s}'; T0=T1=0.; Ta=0.
    for f in (0.8,1.0,1.25):
        tot=new=old=0.
        for k in range(1,13):
            q=d==k; o=np.argsort(-score[q]); cn=np.cumsum(n[q][o]); i=np.searchsorted(cn,f*n[q&keep].sum()); new+=w[q][0]*h[q][o][:i].sum()*k; old+=w[q][0]*h[q&keep].sum()*k; tot+=w[q][0]*h[q].sum()*k
        s+=f' | nodes x{f}: successes {100*new/old:5.1f}% of now'
    print(s+f'   (all there are: {100*tot/old:.0f}%)')
if __name__=='__main__':
    print('depth-weighted successes found for the nodes spent, held-out roots')
    d=ho['depth'].astype(float); g=ho['margin'].astype(float)
    eval_rule('order of trying only',-ho['tried'].astype(float),ho)
    for lab,nm in (('fit: depth, number, gap, history, exchange',[]),('  + all facts',names)):
        Xt=X(tr,nm); bH,sH=fit(Xt,hit(tr)); nd=np.clip(tr['nf'],1,20000).astype(np.float32); l0=np.linalg.lstsq((Xt.T@Xt).astype(float)+np.eye(Xt.shape[1]),(Xt.T@np.log(nd)).astype(float),rcond=None)[0]; bN,sN=fit(Xt,nd,link='poisson',start=l0)
        Xh=X(ho,nm); z=Xh@bH.astype(np.float32); eval_rule(lab,z,ho); eval_rule('      per node',z-Xh@bN.astype(np.float32),ho); np.savez('quiet_fit%d.npz'%(len(nm)>0),bH=bH,bN=bN,sH=sH,sN=sN,names=CN+nm)
    j0=len(CN); o=np.argsort(-abs(bH[j0:])); print('log-odds of success per fact:',' '.join(f'{names[i]} {bH[j0+i]:+.2f}±{2*sH[j0+i]:.2f}' for i in o))
    print('others:',' '.join(f'{n} {v:+.2f}' for n,v in zip(CN,bH)))
