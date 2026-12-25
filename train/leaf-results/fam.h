
#define PC(x) __builtin_popcountll(x)
#define L1(b) __builtin_ctzll(b)
#define FOR(s,b) for(U _b##s=(b);_b##s&&((s=L1(_b##s)),1);_b##s&=_b##s-1)
static inline U fl(U b){return __builtin_bswap64(b);}
static U mir(U b){b=((b>>1)&0x5555555555555555ull)|((b&0x5555555555555555ull)<<1);b=((b>>2)&0x3333333333333333ull)|((b&0x3333333333333333ull)<<2);return ((b>>4)&0x0f0f0f0f0f0f0f0full)|((b&0x0f0f0f0f0f0f0f0full)<<4);}
static int NP[64][64]; static U SPAN[64],FRONT[64],ADJ[8]; // SPAN: squares ahead on three files; FRONT: on its own
static U KN[64],KG[64];
static const int DF[8]={0,1,0,-1,1,1,-1,-1},DR[8]={1,0,-1,0,1,-1,-1,1};
static U ray(int s,int d,U occ){U o=0;int f=s&7,r=s>>3;for(;;){f+=DF[d];r+=DR[d];if(f<0||f>7||r<0||r>7)break;U b=1ull<<(r*8+f);o|=b;if(occ&b)break;}return o;}
static U rk(int s,U o){return ray(s,0,o)|ray(s,1,o)|ray(s,2,o)|ray(s,3,o);} static U bs(int s,U o){return ray(s,4,o)|ray(s,5,o)|ray(s,6,o)|ray(s,7,o);}
static void init(void){int c=0;for(int a=0;a<64;a++)for(int b=a+1;b<64;b++){NP[a][b]=-1;if(a>=8&&b<56&&abs((a&7)-(b&7))<=1)NP[a][b]=4*c++;}
  for(int s=0;s<64;s++){int f=s&7,r=s>>3;SPAN[s]=FRONT[s]=KN[s]=KG[s]=0;for(int q=r+1;q<8;q++)for(int g=f-1;g<=f+1;g++)if(g>=0&&g<8){SPAN[s]|=1ull<<(q*8+g);if(g==f)FRONT[s]|=1ull<<(q*8+g);}
    for(int t=0;t<64;t++){int x=abs((t&7)-f),y=abs((t>>3)-r);if(x*y==2)KN[s]|=1ull<<t;if(s!=t&&x<2&&y<2)KG[s]|=1ull<<t;}}
  for(int f=0;f<8;f++){ADJ[f]=0;for(int g=f-1;g<=f+1;g++)if(g>=0&&g<8)ADJ[f]|=0x0101010101010101ull<<g;}}
// one view: u ours, t theirs; the viewer moves up; mirrored so that its king stands on files a-d. In V.f the same board from the other end.
typedef struct{U u[6],t[6],U0,T0,occ,up,tp,ua,ta;int ku,kt,men;} V; // up tp: passed pawns; ua ta: squares pawns attack
static U pup(U p){return (p&0xfefefefefefefefeull)<<7|(p&0x7f7f7f7f7f7f7f7full)<<9;} static U pdn(U p){return (p&0xfefefefefefefefeull)>>9|(p&0x7f7f7f7f7f7f7f7full)>>7;}
static void view(const U*b,int v,V*o){for(int k=0;k<6;k++){U x=b[k+6*v],y=b[k+6*(v^1)];if(v){x=fl(x);y=fl(y);}o->u[k]=x;o->t[k]=y;}
  if((L1(o->u[5])&7)>=4)for(int k=0;k<6;k++){o->u[k]=mir(o->u[k]);o->t[k]=mir(o->t[k]);}
  o->U0=o->T0=0;for(int k=0;k<6;k++){o->U0|=o->u[k];o->T0|=o->t[k];}o->occ=o->U0|o->T0;o->men=PC(o->occ);o->ku=L1(o->u[5]);o->kt=L1(o->t[5]);o->ua=pup(o->u[0]);o->ta=pdn(o->t[0]);
  o->up=o->tp=0;int s;FOR(s,o->u[0])if(!(SPAN[s]&o->t[0]))o->up|=1ull<<s;U tf=fl(o->t[0]),uf=fl(o->u[0]);FOR(s,tf)if(!(SPAN[s]&uf))o->tp|=1ull<<(s^56);}
#define MIN(a,b) ((a)<(b)?(a):(b))
static int sigc(const U*x){return MIN(PC(x[1]|x[2]),3)*6+MIN(PC(x[3]),2)*2+(x[4]!=0);} // 24
static int klass(const U*x){int m=PC(x[1]|x[2]),r=PC(x[3]),q=x[4]!=0;return q?(m+r?7:6):r?(r>1?5:m?4:3):m>1?2:m;} // 8
static int dist(int a,int b){int f=abs((a&7)-(b&7)),r=abs((a>>3)-(b>>3));return f>r?f:r;}
typedef int (*FN)(const V*,int*);
static int f_pp(const V*v,int*o){int q[16],n=0,m=0,s;U a=v->u[0]|v->t[0];FOR(s,a)if(n<16)q[n++]=s;for(int i=0;i<n;i++)for(int j=i+1;j<n;j++){int k=NP[q[i]][q[j]];if(k>=0)o[m++]=k+2*(v->t[0]>>q[i]&1)+(v->t[0]>>q[j]&1);}return m;}
static int f_pass(const V*v,int*o){int s,n=0;FOR(s,v->up)o[n++]=s;FOR(s,v->tp)o[n++]=64+(s^56);return n;}
static int f_passst(const V*v,int*o){int s,n=0;for(int c=0;c<2;c++){U p=c?v->tp:v->up,me=c?v->T0:v->U0,op=c?v->U0:v->T0,ow=c?v->ta:v->ua;FOR(s,p){int st=c?s-8:s+8;U b=1ull<<st;int z=(op&b)?2:(me&b)?1:0;U fr=c?fl(FRONT[s^56]):FRONT[s];if(!z&&!(fr&v->occ))z=3;o[n++]=((c*64+(c?s^56:s))*4+z)*2+(ow>>s&1);}}return n;}
static int f_passk(const V*v,int*o){int s,n=0;FOR(s,v->up){o[n++]=s*64+v->kt;o[n++]=4096+s*64+v->ku;}FOR(s,v->tp){o[n++]=8192+s*64+v->ku;o[n++]=12288+s*64+v->kt;}return n;}
static int f_passd(const V*v,int*o){int s,n=0;for(int c=0;c<2;c++){U p=c?v->tp:v->up;int me=c?v->kt:v->ku,op=c?v->ku:v->kt;FOR(s,p){int st=c?s-8:s+8,r=c?7-(s>>3):s>>3;o[n++]=(((c*8+r)*8+dist(op,st))*8+dist(me,st));}}return n;} // 1024
static int f_passr(const V*v,int*o){int s,n=0;for(int c=0;c<2;c++){U p=c?v->tp:v->up,mr=c?v->t[3]:v->u[3],or=c?v->u[3]:v->t[3];FOR(s,p){U fr=c?fl(FRONT[s^56]):FRONT[s],fi=0x0101010101010101ull<<(s&7),bh=fi&~fr&~(1ull<<s);o[n++]=(c*64+(c?s^56:s))*16+((mr&bh)!=0)+2*((or&bh)!=0)+4*((mr&fr)!=0)+8*((or&fr)!=0);}}return n;}
static int f_passm(const V*v,int*o){int s,n=0;int a=klass(v->u),b=klass(v->t);FOR(s,v->up)o[n++]=((s)*8+a)*8+b;FOR(s,v->tp)o[n++]=((64+(s^56))*8+b)*8+a;return n;} // 8192
static int fmask(U p){p|=p>>32;p|=p>>16;p|=p>>8;return p&255;}
static int f_files(const V*v,int*o){o[0]=fmask(v->u[0]);o[1]=256+fmask(v->t[0]);return 2;}
static int f_tri(const V*v,int*o){int st[8];for(int f=0;f<8;f++){U m=0x0101010101010101ull<<f;st[f]=MIN(PC(v->u[0]&m),2)*3+MIN(PC(v->t[0]&m),2);}for(int f=0;f<6;f++)o[f]=((f*9+st[f])*9+st[f+1])*9+st[f+2];return 6;} // 4374
static int f_mat(const V*v,int*o){int d=PC(v->u[0])-PC(v->t[0]);d=d<-3?-3:d>3?3:d;o[0]=(sigc(v->u)*24+sigc(v->t))*7+d+3;return 1;} // 4032
static int f_matp(const V*v,int*o){int a=PC(v->u[0]),b=PC(v->t[0]);o[0]=(klass(v->u)*8+klass(v->t))*81+a*9+b;return 1;} // 5184
static int f_kk(const V*v,int*o){o[0]=((v->U0|v->T0)==(v->u[0]|v->t[0]|v->u[5]|v->t[5])?4096:0)+v->ku*64+v->kt;return 1;} // 8192
static int f_pk(const V*v,int*o){int s,n=0;FOR(s,v->u[0]){o[n++]=s*64+v->kt;o[n++]=4096+s*64+v->ku;}FOR(s,v->t[0]){o[n++]=8192+s*64+v->ku;o[n++]=12288+s*64+v->kt;}return n;}
static int f_rfile(const V*v,int*o){int s,n=0;for(int c=0;c<2;c++)FOR(s,c?v->t[3]:v->u[3]){U m=0x0101010101010101ull<<(s&7);o[n++]=(c*64+s)*4+((v->u[0]&m)!=0)*2+((v->t[0]&m)!=0);}return n;} // 512
static int f_mob(const V*v,int*o){static const int B0[5]={0,0,9,23,38};int s,n=0;for(int c=0;c<2;c++){const U*x=c?v->t:v->u;U bad=(c?v->T0:v->U0)|(c?v->ua:v->ta);FOR(s,x[1])o[n++]=c*66+B0[1]+PC(KN[s]&~bad);FOR(s,x[2])o[n++]=c*66+B0[2]+PC(bs(s,v->occ)&~bad);FOR(s,x[3])o[n++]=c*66+B0[3]+PC(rk(s,v->occ)&~bad);FOR(s,x[4])o[n++]=c*66+B0[4]+PC((rk(s,v->occ)|bs(s,v->occ))&~bad);}return n;} // 132
static int f_bish(const V*v,int*o){int s,n=0;const U LT=0x55aa55aa55aa55aaull;for(int c=0;c<2;c++){U me=c?v->t[0]:v->u[0],op=c?v->u[0]:v->t[0];FOR(s,c?v->t[2]:v->u[2]){U m=(LT>>s&1)?LT:~LT;o[n++]=(c*9+PC(me&m))*9+PC(op&m);}}return n;} // 162
static int f_shel(const V*v,int*o){int n=0;for(int c=0;c<2;c++){int k=c?v->kt:v->ku;U me=c?fl(v->t[0]):v->u[0],op=c?fl(v->u[0]):v->t[0];int kf=k&7,kr=c?7-(k>>3):k>>3;kr=MIN(kr,3);for(int d=-1;d<2;d++){int f=kf+d;if(f<0||f>7)continue;U m=0x0101010101010101ull<<f,ah=~0ull<<(8*MIN(kr,7));U a=me&m&ah,b=op&m&ah;int ra=a?L1(a)>>3:0,rb=b?L1(b)>>3:0;o[n++]=((((c*3+d+1)*8+kf)*4+kr)*7+ra)*7+rb;}}return n;} // 9408
static int f_ring(const V*v,int*o){for(int c=0;c<2;c++){int k=c?v->kt:v->ku,s;const U*x=c?v->u:v->t;U z=KG[k]|1ull<<k;int a[5]={0};FOR(s,x[1])a[1]+=(KN[s]&z)!=0;FOR(s,x[2])a[2]+=(bs(s,v->occ)&z)!=0;FOR(s,x[3])a[3]+=(rk(s,v->occ)&z)!=0;FOR(s,x[4])a[4]+=((rk(s,v->occ)|bs(s,v->occ))&z)!=0;int esc=PC(KG[k]&~(c?v->T0:v->U0));o[c]=((((c*3+MIN(a[1],2))*3+MIN(a[2],2))*3+MIN(a[3],2))*2+MIN(a[4],1))*9+esc;}return 2;} // 972
static int f_facts(const V*v,int*o){int n=0;const U Q=0x0f0f0f0f0f0f0f0full;U P=v->u[0]|v->t[0];U lk=(v->u[0]<<8)&v->t[0];o[n++]=MIN(PC(lk),7);int nq=!(v->u[4]|v->t[4]);U A=v->u[1]|v->u[2]|v->u[3]|v->u[4],B=v->t[1]|v->t[2]|v->t[3]|v->t[4];o[n++]=8+nq;o[n++]=10+(!A&&!B);o[n++]=12+((P&Q)&&(P&~Q));
  const U LT=0x55aa55aa55aa55aaull;int ob=PC(v->u[2])==1&&PC(v->t[2])==1&&((v->u[2]&LT)!=0)!=((v->t[2]&LT)!=0);o[n++]=14+(ob?((A&~v->u[2])||(B&~v->t[2])?1:2):0);o[n++]=17+MIN(PC(v->up),3);o[n++]=21+MIN(PC(v->tp),3);U a6=0xffff0000000000ull;o[n++]=25+((v->up&a6)!=0);o[n++]=27+((fl(v->tp)&a6)!=0);o[n++]=29+((A&~v->u[3])==0&&(B&~v->t[3])==0&&(A|B));return n;} // 31
static int f_psq(const V*v,int*o){int n=0,s;for(int k=0;k<6;k++){FOR(s,v->u[k])o[n++]=k*64+s;FOR(s,v->t[k])o[n++]=384+k*64+s;}return n;} // 768: a negative control, every net has it
static int f_kpb(const V*v,int*o){int s,n=0;U sf=~(v->ta);for(int c=0;c<2;c++)FOR(s,c?v->t[0]:v->u[0]){U m=0x0101010101010101ull<<(s&7);U me=c?fl(v->t[0]):v->u[0],op=c?fl(v->u[0]):v->t[0];int q=c?s^56:s;U ad=ADJ[q&7]&~m;int iso=!(me&ad),opp=(op&FRONT[q])!=0,ps=!(op&SPAN[q]),cand=PC(op&SPAN[q]&ad)<=PC(me&ad);o[n++]=(((c*64+q)*2+iso)*2+opp)*2*2+ps*2+cand;}(void)sf;return n;} // 2048
static int f_passone(const V*v,int*o){int s,n=0;for(int c=0;c<2;c++){U p=c?v->tp:v->up,me=c?v->T0:v->U0,op=c?v->U0:v->T0,ow=c?v->ta:v->ua,mr=c?v->t[3]:v->u[3],or=c?v->u[3]:v->t[3];FOR(s,p){int st=c?s-8:s+8,q=c?s^56:s;U b=1ull<<st;int z=(op&b)?2:(me&b)?1:0;U fr=c?fl(FRONT[q]):FRONT[s],fi=0x0101010101010101ull<<(s&7),bh=fi&~fr&~(1ull<<s);if(!z&&!(fr&v->occ))z=3;o[n++]=(((c*48+q-8)*4+z)*2+(ow>>s&1))*16+((mr&bh)!=0)+2*((or&bh)!=0)+4*((mr&fr)!=0)+8*((or&fr)!=0);}}return n;} // 12288
static const struct{const char*n;FN f;int p;}FAM[]={{"pp",f_pp,1488},{"pass",f_pass,128},{"passst",f_passst,1024},{"passk",f_passk,16384},{"passd",f_passd,1024},{"passr",f_passr,2048},{"passm",f_passm,8192},{"files",f_files,512},{"tri",f_tri,4374},{"mat",f_mat,4032},{"matp",f_matp,5184},{"kk",f_kk,8192},{"pk",f_pk,16384},{"rfile",f_rfile,512},{"mob",f_mob,132},{"bish",f_bish,162},{"shel",f_shel,9408},{"ring",f_ring,972},{"facts",f_facts,31},{"psq",f_psq,768},{"kpb",f_kpb,2048},{"passone",f_passone,12288}};
