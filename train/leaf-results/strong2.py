"""strong2.py: EVERY quiet position of our own matches at 10+0.1 or longer, as 32-byte records with the result, the strong search's own score, its score 16 plies on. AdvantageLab (after KnowledgeMind's strong.py)"""
import re,sys,os,glob,random,chess,numpy as np
from multiprocessing import Pool
H=os.environ.get('MATCHES','matches/'); mv=re.compile(r'([A-Za-z][^\s{}]*) \{([+-]?M?\d+(?:\.\d+)?)/(\d+)[^}]*\}')
BAD=('sf30-sf28','smoke','look','unanswered')
def rec(b,ply,res):
    r=np.zeros(32,np.uint8); r[:8]=np.frombuffer(b.occupied.to_bytes(8,'little'),np.uint8); i=0
    for s in chess.scan_forward(b.occupied):
        p=b.piece_type_at(s); r[8+i//2]|=(p-1+(0 if b.occupied_co[True]>>s&1 else 6))<<(4*(i&1)); i+=1
    r[28]=b.king(True); r[29]=b.king(False); r[26]=res; r[27]=0 if b.turn else 1; r[30:32]=np.frombuffer(min(ply,65535).to_bytes(2,'little'),np.uint8); return r
def one(f):
    R=[];own=[];lat=[];g_=[];pl=[]; bad=0; n=0
    for k,g in enumerate(open(f,errors='replace').read().split('[Event ')[1:]):
        r=re.search(r'\[Result "(\S+)"\]',g).group(1); fen=re.search(r'\[FEN "([^"]+)"',g); tc=re.search(r'\[TimeControl "(\d+)[+"]',g)
        if r=='*' or not fen or not tc or int(tc.group(1))<10 or 'Termination "time' in g or 'abandon' in g or g.count('EngineWhiteName "MoruMori')+g.count('EngineBlackName "MoruMori')!=2: bad+=1; continue
        rd=int(re.search(r'\[Round "(\d+)',g).group(1)); res={'1-0':2,'0-1':0,'1/2-1/2':1}[r]; M=mv.findall(g[g.rindex(']\n'):].replace('\n',' ')); b=chess.Board(fen.group(1),chess960=True); last=False; n+=1
        sc=[(9999 if s[0]!='-' else -9999) if 'M' in s else round(100*float(s)) for _,s,_ in M]; want=[]
        for i,(san,s,_) in enumerate(M):
            want.append(not last and 'x' not in san and '=' not in san and abs(sc[i])<=2500); last=san[-1] in '+#'
        if not any(want): continue
        try:
            for i,(san,s,_) in enumerate(M):
                if want[i] and not b.is_check() and b.fullmove_number<2000:
                    R.append(rec(b,b.ply(),res)); R[-1][24:26]=np.frombuffer(np.int16(min(b.halfmove_clock,200)).tobytes(),np.uint8); own.append(sc[i]); lat.append(sc[i+16] if i+16<len(sc) else 30000); g_.append(rd); pl.append(i)
                b.push(b.parse_san(san))
        except ValueError: bad+=1
    return f,(np.stack(R) if R else np.zeros((0,32),np.uint8)),np.array(own,np.int16),np.array(lat,np.int16),np.array(g_,np.int32),n,bad
if __name__=='__main__':
    J=[f for d in sorted(os.listdir(H)) if not d.startswith(BAD) for f in sorted(glob.glob(H+d+'/*.pgn'))]; random.Random(5).shuffle(J); gid={};names={}; O=[open(x,'wb') for x in ('s.bin','a/own.i16','later.i16','res.u8','g.i32','m.u8','clock.u8')]; N=n=bad=0; per={}
    with Pool(6) as p:
        for f,R,o,l,rd,k,b_ in p.imap_unordered(one,J):
            m=os.path.basename(os.path.dirname(f)); mi=names.setdefault(m,len(names)); bad+=b_; n+=k; per[m]=per.get(m,0)+k
            if not len(R): continue
            u,iv=np.unique(rd,return_inverse=True); base=len(gid); [gid.setdefault((f,x),len(gid)) for x in u]
            clk=R[:,24].copy(); R[:,24:26]=0; y=np.where(R[:,27]&1,2-R[:,26],R[:,26]).astype(np.uint8)
            R.tofile(O[0]); np.clip(o.astype(int)*8,-32767,32767).astype('<i2').tofile(O[1]); l.astype('<i2').tofile(O[2]); y.tofile(O[3]); (iv+base).astype('<i4').tofile(O[4]); np.full(len(R),mi,np.uint8).tofile(O[5]); clk.tofile(O[6]); N+=len(R)
    print(len(J),'files',N,'rows',n,'games',len(gid),'pairs',bad,'left out'); import json; json.dump(names,open('names.json','w')); print(per)
