// rank_heads.c: teaches the last layers of a finished 1,024 wide network the
// ORDER of quiet moves on the CPU, its inputs frozen, with the integers of the
// engine in the forward pass. Dead as a way to train unless EXPERIMENTS.md says
// otherwise ("A ruler from the order of quiet moves"). Moves come from
// `MoruMori-1 movepairs`.
//   gcc -O3 -march=native -ffast-math -fno-finite-math-only -fopenmp -o rank_heads rank_heads.c -lm
//   rank_heads NET OUT MOVES ROWS.bin NROWS PASSES RATE WEIGHT_ORDER WEIGHT_HOLD TEMPERATURE THREADS
// The first half reads positions and is taken over from our labelling tool:
// council.c: static answers of several nets of ours at once, for 32-byte records. The feature lists are made once a position, all nets read them. CouncilLab, 2026-12-24.
// council THREADS IN.bin FIRST COUNT(0: all) NET.nnue=OUT.i16 ...   out: int16 a row, centipawns x 8, side to move's view
// Same integers up to the products and the same head as netlab/zoo5.c (checked), AVX2 + BMI2.
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <math.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/stat.h>
#include <sys/mman.h>
#include <immintrin.h>
#include <omp.h>
typedef uint64_t U; typedef uint8_t u8;
#define BL 256
#define CH (1l<<21)
#ifndef REG
#define REG (1l<<17)
#endif
#define PMAX 480  // the longest list: 8 + 2 x (32 pieces, at most 128 threats and 60 pairs) 16-bit numbers
#ifndef AHEAD
#define AHEAD 2
#endif
static const int DF[8]={0,1,0,-1,1,1,-1,-1},DR[8]={1,0,-1,0,1,-1,-1,1},NF[8]={1,2,2,1,-1,-2,-2,-1},NR[8]={2,1,-1,-2,-2,-1,1,2};
static U PAT[6][64],PAWN[2][64],RM[64],BM[64],*RT[64],*BT[64]; static int BEF[6][65],BASE[10][10],PN[64][64];
static U ray(int s,int d,U occ){U o=0;int f=s&7,r=s>>3;for(;;){f+=DF[d];r+=DR[d];if(f<0||f>7||r<0||r>7)break;U b=1ull<<(r*8+f);o|=b;if(occ&b)break;}return o;}
static U rks(int s,U o){return ray(s,0,o)|ray(s,1,o)|ray(s,2,o)|ray(s,3,o);} static U bss(int s,U o){return ray(s,4,o)|ray(s,5,o)|ray(s,6,o)|ray(s,7,o);}
static inline U rk(int s,U o){return RT[s][_pext_u64(o,RM[s])];} static inline U bs(int s,U o){return BT[s][_pext_u64(o,BM[s])];}
static int kind(int a){return a%5==0?a/5:a%5+1;}
static void init(void){
  for(int s=0;s<64;s++){int f=s&7,r=s>>3; for(int c=0;c<2;c++){U o=0;int q=c?r-1:r+1;if(q>=0&&q<8){if(f)o|=1ull<<(q*8+f-1);if(f<7)o|=1ull<<(q*8+f+1);}PAWN[c][s]=o;}
    PAT[0][s]=(r>0&&r<7)?PAWN[0][s]:0;PAT[1][s]=(r>0&&r<7)?PAWN[1][s]:0; U n=0;for(int i=0;i<8;i++){int a=f+NF[i],b=r+NR[i];if(a>=0&&a<8&&b>=0&&b<8)n|=1ull<<(b*8+a);}PAT[2][s]=n;PAT[3][s]=bss(s,0);PAT[4][s]=rks(s,0);PAT[5][s]=PAT[3][s]|PAT[4][s];
    RM[s]=PAT[4][s];BM[s]=PAT[3][s];int a=__builtin_popcountll(RM[s]),b=__builtin_popcountll(BM[s]);RT[s]=malloc(8ull<<a);BT[s]=malloc(8ull<<b);for(U i=0;i<1ull<<a;i++)RT[s][i]=rks(s,_pdep_u64(i,RM[s]));for(U i=0;i<1ull<<b;i++)BT[s][i]=bss(s,_pdep_u64(i,BM[s]));}
  for(int k=0;k<6;k++){BEF[k][0]=0;for(int s=0;s<64;s++)BEF[k][s+1]=BEF[k][s]+__builtin_popcountll(PAT[k][s]);}
  int T[5]={1<<1|1<<3,31,15,15,31},n=0;for(int a=0;a<10;a++)for(int v=0;v<10;v++){BASE[a][v]=-1;if(T[a%5]>>(v%5)&1){BASE[a][v]=n;n+=BEF[kind(a)][64];}} if(n!=59808)exit(9);
  int c=0;for(int a=0;a<64;a++)for(int b=a+1;b<64;b++){PN[a][b]=-1;if(a>=8&&b<56&&abs((a&7)-(b&7))<=1)PN[a][b]=4*c++;} if(c!=372)exit(9);}
typedef struct{int H,KB,K,pp,thr;u8 km[32];int8_t*W,*T;int16_t*B;float*w1[8],b1[8][16],*w2[8],b2[8][32],w3[8][32],b3[8],sc;int fd;const char*out;}Net;
static void*huge(size_t n){n=(n+(2<<20)-1)>>21<<21;void*p=aligned_alloc(2<<20,n);madvise(p,n,MADV_HUGEPAGE);return p;}
#define RD(p,n) if(fread(p,1,n,f)!=(size_t)(n)){fprintf(stderr,"short %s\n",path);exit(3);}
static void load(Net*N,const char*path){FILE*f=fopen(path,"rb");if(!f){perror(path);exit(3);}u8 h[64];RD(h,64);uint32_t w[16];memcpy(w,h,64);int l1=(w[4]>>16)?(w[4]>>16):16,H=N->H=w[2];N->KB=w[3];N->K=w[15]?w[15]:H;memcpy(N->km,h+20,32);int t=w[14];N->pp=t>>8&1;int pr=(t>>9&7)?(t>>9&7):5;N->thr=t&255;if(w[1]!=3||l1!=16||N->thr!=2||N->K!=192||H%64||(N->pp&&pr!=5)){fprintf(stderr,"%s: another form\n",path);exit(3);}
  size_t n=(size_t)N->KB*768*H;N->W=huge(n);RD(N->W,n);N->B=aligned_alloc(64,2*H);RD(N->B,2*H);int8_t*a=malloc(16*H),c[1024];int32_t z[32];int16_t s[32];
  for(int k=0;k<8;k++){N->w1[k]=aligned_alloc(64,64*H);RD(a,16*H);for(int j=0;j<16;j++)for(int i=0;i<H;i++)N->w1[k][i*16+j]=a[j*H+i]/64.f/127.f;RD(z,64);for(int j=0;j<16;j++)N->b1[k][j]=z[j]/8128.f;N->w2[k]=aligned_alloc(64,4096);RD(c,1024);for(int j=0;j<32;j++)for(int i=0;i<32;i++)N->w2[k][i*32+j]=c[j*32+i]/64.f;RD(z,128);for(int j=0;j<32;j++)N->b2[k][j]=z[j]/8128.f;RD(s,64);for(int j=0;j<32;j++)N->w3[k][j]=s[j]/1024.f;RD(z,4);N->b3[k]=z[0]/(127.f*1024.f);}
  N->sc=w[13]/1024.f;n=59808l*192;N->T=huge(n+1488*192);RD(N->T,n);if(N->pp)RD(N->T+n,1488*192);free(a);fclose(f);}
typedef struct{int np,b;u8 kv[2];uint16_t pf[2][32];int nt[2],npp[2];int th[2][256],pq[2][128];}Fe;
static void feats(const u8*r,Fe*F){U occ;memcpy(&occ,r,8);u8 bd[64];int np=0,pw[16],nw=0;for(U o=occ;o;np++,o&=o-1){int s=__builtin_ctzll(o);bd[s]=(r[8+np/2]>>(4*(np&1)))&15;}
  int stm=r[27]&1,ks[2]={r[28],r[29]},b=(np-2)/4;F->b=b>7?7:b;F->np=np;int fl[2];
  for(int v=0;v<2;v++){int p=stm^v,k=ks[p]^(p*56),m=(k&7)>=4?7:0;k^=m;fl[v]=p*56|m;F->kv[v]=(k>>3)*4+(k&7);F->nt[v]=F->npp[v]=0;}
  int i=0;for(U o=occ;o;i++,o&=o-1){int s=__builtin_ctzll(o),c=bd[s],t=c%6,cc=c/6;if(t==0&&nw<16)pw[nw++]=s;for(int v=0;v<2;v++)F->pf[v][i]=((cc^stm^v)*384+t*64+(s^fl[v]));if(t==5)continue;
    U tg=occ&(t==0?PAWN[cc][s]:t==1?PAT[2][s]:t==2?bs(s,occ):t==3?rk(s,occ):bs(s,occ)|rk(s,occ));for(;tg;tg&=tg-1){int e=__builtin_ctzll(tg),tc=bd[e],tt=tc%6;if(tt==5)continue;
      for(int v=0;v<2;v++){int p=stm^v,aa=(cc^p)*5+t,vv=((tc/6)^p)*5+tt,f=s^fl[v],to=e^fl[v];if(BASE[aa][vv]<0||(tt==t&&f>to))continue;int kk=kind(aa);F->th[v][F->nt[v]++]=BASE[aa][vv]+BEF[kk][f]+__builtin_popcountll(PAT[kk][f]&((1ull<<to)-1));}}}
  for(int v=0;v<2;v++){int q[16],cl[16],p=stm^v;for(int x=0;x<nw;x++){int t=pw[x]^fl[v],y=x;int col=(bd[pw[x]]/6)^p;while(y>0&&q[y-1]>t){q[y]=q[y-1];cl[y]=cl[y-1];y--;}q[y]=t;cl[y]=col;}
    for(int x=0;x<nw;x++)for(int z=x+1;z<nw;z++){int n=PN[q[x]][q[z]];if(n>=0)F->pq[v][F->npp[v]++]=59808+n+2*cl[x]+cl[z];}}}
static inline void tile(int16_t*a,const int8_t*const*rw,int n,int at,int regs){__m256i A[12];for(int j=0;j<regs;j++)A[j]=_mm256_load_si256((void*)(a+at+16*j));for(int i=0;i<n;i++){const int8_t*x=rw[i]+at;for(int j=0;j<regs;j++)A[j]=_mm256_add_epi16(A[j],_mm256_cvtepi8_epi16(_mm_load_si128((void*)(x+16*j))));}for(int j=0;j<regs;j++)_mm256_store_si256((void*)(a+at+16*j),A[j]);}
typedef struct{uint8_t np,b,kv[2],nt[2],npp[2];}Hd;
static const uint16_t*skip(const uint16_t*p){const Hd*h=(const Hd*)p;return p+4+2*h->np+h->nt[0]+h->nt[1]+h->npp[0]+h->npp[1];}
static uint16_t*packf(const Fe*F,uint16_t*p){Hd h={F->np,F->b,{F->kv[0],F->kv[1]},{F->nt[0],F->nt[1]},{F->npp[0],F->npp[1]}};memcpy(p,&h,8);p+=4;for(int v=0;v<2;v++){for(int i=0;i<F->np;i++)*p++=F->pf[v][i];for(int i=0;i<F->nt[v];i++)*p++=F->th[v][i];for(int i=0;i<F->npp[v];i++)*p++=F->pq[v][i];}return p;}
static inline void pre(const Net*N,const uint16_t*p){const Hd*h=(const Hd*)p;p+=4;for(int v=0;v<2;v++){const int8_t*w=N->W+(size_t)N->km[h->kv[v]]*768*N->H;for(int i=0;i<h->np;i++){const char*x=(const char*)w+(size_t)*p++*N->H;for(int k=0;k<N->H;k+=64)_mm_prefetch(x+k,_MM_HINT_T0);}int n=h->nt[v]+(N->pp?h->npp[v]:0);for(int i=0;i<n;i++){const char*x=(const char*)N->T+(size_t)p[i]*192;_mm_prefetch(x,_MM_HINT_T0);_mm_prefetch(x+64,_MM_HINT_T0);_mm_prefetch(x+128,_MM_HINT_T0);}p+=h->nt[v]+h->npp[v];}}
static float eval(const Net*N,const uint16_t*L){const Hd*F=(const Hd*)L;L+=4;int H=N->H,h2=H/2;int16_t acc[2][1024]__attribute__((aligned(64)));const int8_t*rw[512];
  __m256 y0=_mm256_loadu_ps(N->b1[F->b]),y1=_mm256_loadu_ps(N->b1[F->b]+8);const float*w1=N->w1[F->b];const __m256i z=_mm256_setzero_si256(),m=_mm256_set1_epi16(255),h=_mm256_set1_epi16(256);
  for(int v=0;v<2;v++){int16_t*a=acc[v];memcpy(a,N->B,2*H);const int8_t*w=N->W+(size_t)N->km[F->kv[v]]*768*H;int n=0;for(int i=0;i<F->np;i++)rw[n++]=w+(size_t)L[i]*H;L+=F->np;int pc=n;
    for(int i=0;i<F->nt[v];i++)rw[n++]=N->T+(size_t)L[i]*192;L+=F->nt[v];if(N->pp)for(int i=0;i<F->npp[v];i++)rw[n++]=N->T+(size_t)L[i]*192;L+=F->npp[v];
    tile(a,rw,n,0,12);int at=192;for(;at+192<=H;at+=192)tile(a,rw,pc,at,12);if(at<H)tile(a,rw,pc,at,(H-at)/16);
    for(int i=0;i<h2;i+=16){__m256i c=_mm256_min_epi16(_mm256_max_epi16(_mm256_load_si256((void*)(a+i)),z),m),d=_mm256_min_epi16(_mm256_max_epi16(_mm256_load_si256((void*)(a+i+h2)),z),m),x=_mm256_srli_epi16(_mm256_add_epi16(_mm256_mullo_epi16(c,d),h),9);
      uint32_t k=~_mm256_movemask_epi8(_mm256_cmpeq_epi16(x,z))&0x55555555u;if(!k)continue;uint16_t t[16]__attribute__((aligned(32)));_mm256_store_si256((void*)t,x);
      for(;k;k&=k-1){int j=__builtin_ctz(k)>>1;const float*q=w1+(size_t)(v*h2+i+j)*16;__m256 e=_mm256_set1_ps(t[j]);y0=_mm256_fmadd_ps(e,_mm256_load_ps(q),y0);y1=_mm256_fmadd_ps(e,_mm256_load_ps(q+8),y1);}}}
  float y[16],x2[32],s[32]__attribute__((aligned(32)));_mm256_storeu_ps(y,y0);_mm256_storeu_ps(y+8,y1);for(int j=0;j<16;j++){float g=y[j],q=g*g*(8128.f*8128.f/524288.f/127.f);x2[j]=q>1?1:q;x2[16+j]=g<0?0:g>1?1:g;}
  memcpy(s,N->b2[F->b],128);const float*w2=N->w2[F->b];for(int i=0;i<32;i++){float g=x2[i];if(g==0)continue;for(int j=0;j<32;j++)s[j]+=g*w2[i*32+j];}
  float r=N->b3[F->b]+y[15];for(int j=0;j<32;j++){float g=s[j]<0?0:s[j]>1?1:s[j];r+=g*N->w3[F->b][j];}return r*N->sc;}

#include <sys/stat.h>
static void prod(const Net*N,const uint16_t*L,u8*x){const Hd*F=(const Hd*)L;L+=4;int H=N->H,hh=H/2;int16_t acc[2][1024]__attribute__((aligned(64)));const int8_t*rw[512];
  for(int v=0;v<2;v++){int16_t*a=acc[v];memcpy(a,N->B,2*H);const int8_t*w=N->W+(size_t)N->km[F->kv[v]]*768*H;int n=0;for(int i=0;i<F->np;i++)rw[n++]=w+(size_t)L[i]*H;L+=F->np;int pc=n;
    for(int i=0;i<F->nt[v];i++)rw[n++]=N->T+(size_t)L[i]*192;L+=F->nt[v];if(N->pp)for(int i=0;i<F->npp[v];i++)rw[n++]=N->T+(size_t)L[i]*192;L+=F->npp[v];
    tile(a,rw,n,0,12);int at=192;for(;at+192<=H;at+=192)tile(a,rw,pc,at,12);if(at<H)tile(a,rw,pc,at,(H-at)/16);
    for(int j=0;j<hh;j++){int c=a[j],d=a[j+hh];c=c<0?0:c>255?255:c;d=d<0?0:d>255?255:d;x[v*hh+j]=(c*d+256)>>9;}}}

#ifndef MH
#define MH 1024
#endif
typedef struct{float w1[8][16][MH],b1[8][16],w2[8][32][32],b2[8][32],w3[8][32],b3[8];}Q; static Q p,q,gT[16],m,v2_;
#define SQ (8128.f*8128.f/524288.f/127.f)
#define NP (sizeof(Q)/4)
static float cl(float x){return x<0?0:x>1?1:x;}
static void rnd(void){ // the integers the engine will use
  float*a=(float*)p.w1,*b=(float*)q.w1;for(long i=0;i<8l*16*MH;i++){float z=nearbyintf(a[i]*64);z=z>127?127:z<-127?-127:z;b[i]=z/64;}
  a=(float*)p.w2;b=(float*)q.w2;for(long i=0;i<8*1024;i++){float z=nearbyintf(a[i]*64);z=z>127?127:z<-127?-127:z;b[i]=z/64;}
  a=(float*)p.w3;b=(float*)q.w3;for(long i=0;i<256;i++)b[i]=nearbyintf(a[i]*1024)/1024;
  memcpy(q.b1,p.b1,sizeof p.b1);memcpy(q.b2,p.b2,sizeof p.b2);memcpy(q.b3,p.b3,sizeof p.b3);}
typedef struct{float y1[16],x2[32],y2[32],c2[32];}A;
static float fw(const u8*X,int b,A*t){float x[MH];for(int j=0;j<MH;j++)x[j]=X[j]*(1/127.f);for(int k=0;k<16;k++){float s=0;const float*w=q.w1[b][k];
  #pragma omp simd reduction(+:s)
  for(int j=0;j<MH;j++)s+=w[j]*x[j];s+=q.b1[b][k];t->y1[k]=s;float z=s*s*SQ;t->x2[k]=z>1?1:z;t->x2[16+k]=cl(s);}float o=q.b3[b]+t->y1[15];for(int k=0;k<32;k++){float s=0;for(int j=0;j<32;j++)s+=q.w2[b][k][j]*t->x2[j];s+=q.b2[b][k];t->y2[k]=s;t->c2[k]=cl(s);o+=t->c2[k]*q.w3[b][k];}return o;}
static void bw(const u8*X,int b,const A*t,float e,Q*g){float gx[32]={0};g->b3[b]+=e;for(int k=0;k<32;k++){g->w3[b][k]+=e*t->c2[k];if(t->y2[k]<0||t->y2[k]>1)continue;float a=e*q.w3[b][k];g->b2[b][k]+=a;for(int j=0;j<32;j++){g->w2[b][k][j]+=a*t->x2[j];gx[j]+=a*q.w2[b][k][j];}}
  for(int k=0;k<16;k++){float y=t->y1[k],a=(y*y*SQ<=1?gx[k]*2*y*SQ:0)+((y>=0&&y<=1)?gx[16+k]:0)+(k==15?e:0);if(a==0)continue;g->b1[b][k]+=a;a*=1/127.f;float*w=g->w1[b][k];
  #pragma omp simd
  for(int j=0;j<MH;j++)w[j]+=a*X[j];}}
static float pr(float o){return 1/(1+expf(-o));}
static u8*rdall(const char*f,long*n){struct stat st;if(stat(f,&st))exit(5);u8*b=malloc(st.st_size);FILE*h=fopen(f,"rb");if(fread(b,1,st.st_size,h)!=st.st_size)exit(5);fclose(h);*n=st.st_size;return b;}
// rk NET.nnue OUT.nnue GROUPS(40-byte moves) ROWS.bin NROWS PASSES LR WEIGHT_ORDER WEIGHT_HOLD TAU THREADS
int main(int c,char**v){init();Net N;load(&N,v[1]);if(N.H!=MH)return 9;long nb;u8*G=rdall(v[3],&nb);long nm=nb/40,nr=atol(v[5]);double ep=atof(v[6]),lr=atof(v[7]),wo=atof(v[8]),wh=atof(v[9]),tau=atof(v[10]);int nt=atoi(v[11]);if(nt>16)nt=16;omp_set_num_threads(nt);
  u8*Rr=malloc(nr*32);FILE*f=fopen(v[4],"rb");if(fread(Rr,32,nr,f)!=nr)return 4;fclose(f);long n=nm+nr;u8*X=huge(n*MH),*B=malloc(n);
  long*gs=malloc((nm+1)*8),ng=0;for(long i=0;i<nm;i++){if(i==0||memcmp(G+40*i+32,G+40*(i-1)+32,4))gs[ng++]=i;}gs[ng]=nm;
  #pragma omp parallel
  {uint16_t P[PMAX];Fe F;
  #pragma omp for schedule(static,4096)
  for(long i=0;i<n;i++){feats(i<nm?G+40*i:Rr+32*(i-nm),&F);packf(&F,P);prod(&N,P,X+i*MH);B[i]=F.b;}}
  float sc=N.sc;for(int b=0;b<8;b++){for(int k=0;k<16;k++){for(int j=0;j<MH;j++)p.w1[b][k][j]=N.w1[b][j*16+k]*127.f;p.b1[b][k]=N.b1[b][k];}for(int k=0;k<32;k++){for(int j=0;j<32;j++)p.w2[b][k][j]=N.w2[b][j*32+k];p.b2[b][k]=N.b2[b][k];p.w3[b][k]=N.w3[b][k];}p.b3[b]=N.b3[b];}
  rnd();float*o0=malloc(4*n);
  #pragma omp parallel for schedule(static,4096)
  for(long i=0;i<n;i++){A t;o0[i]=pr(sc/400*fw(X+i*MH,B[i],&t));}
  long BG=1024,BR=2048,steps=ep*ng/BG;U r=99;double lo=0,lh=0;
  for(long s=0;s<steps;s++){static long pg[1024],pq[2048];for(int i=0;i<BG;i++){r^=r<<13;r^=r>>7;r^=r<<17;pg[i]=(r>>8)%ng;}for(int i=0;i<BR;i++){r^=r<<13;r^=r>>7;r^=r<<17;pq[i]=nm+(r>>8)%nr;}
    double a_=0,h_=0;
    #pragma omp parallel reduction(+:a_,h_)
    {Q*g=&gT[omp_get_thread_num()];memset(g,0,sizeof*g);A t[32];
     #pragma omp for schedule(static,16)
     for(int z=0;z<BG;z++){long a=gs[pg[z]],k=gs[pg[z]+1]-a;if(k>32)k=32;float o[32],mx=-1e9,S=0;int best=0;for(int i=0;i<k;i++){o[i]=fw(X+(a+i)*MH,B[a+i],t+i);if(G[40*(a+i)+38])best=i;float u=-sc*o[i]/tau;if(u>mx)mx=u;}
       float e[32];for(int i=0;i<k;i++){e[i]=expf(-sc*o[i]/tau-mx);S+=e[i];}a_-=logf(e[best]/S);
       for(int i=0;i<k;i++){float d=((i==best)-e[i]/S)*sc/tau*wo/BG; /* d loss / d o: loss=-log p, u=-sc o/tau */ float P1=pr(sc/400*o[i]),dh=P1-o0[a+i];h_+=dh*dh/k*.5;d+=wh*2*dh*P1*(1-P1)*sc/400/(k*2.f*BG);bw(X+(a+i)*MH,B[a+i],t+i,d,g);}}
     #pragma omp for schedule(static,64)
     for(int z=0;z<BR;z++){long i=pq[z];float o=fw(X+i*MH,B[i],t),P1=pr(sc/400*o),dh=P1-o0[i];h_+=dh*dh*.5*BG/BR;bw(X+i*MH,B[i],t,wh*2*dh*P1*(1-P1)*sc/400/(2.f*BR),g);}
    }
    lo+=a_/BG;lh+=h_/BG;double l=lr*.5*(1+cos(M_PI*s/steps)),k1=1-pow(.9,s+1),k2=1-pow(.999,s+1);float s1=l/k1,i2=1/k2;float*a=(float*)&p,*mm=(float*)&m,*vv=(float*)&v2_;
    #pragma omp parallel for schedule(static)
    for(long i=0;i<NP;i++){float g=0;for(int t=0;t<nt;t++)g+=((float*)&gT[t])[i];mm[i]=.9f*mm[i]+.1f*g;vv[i]=.999f*vv[i]+.001f*g*g;a[i]-=s1*mm[i]/(sqrtf(vv[i]*i2)+1e-8f);}
    rnd();
    long ev=steps/8;if(ev<1)ev=1;if((s+1)%ev==0){printf("step %ld of %ld: order %.4f, moved %.1f\n",s+1,steps,lo/ev,1e5*lh/ev);fflush(stdout);lo=lh=0;}}
  // the net file: the old one with new last layers
  long fn;u8*W=rdall(v[1],&fn);u8*o=W+64+(size_t)N.KB*768*MH+2*MH;
  for(int b=0;b<8;b++){int8_t*w=(int8_t*)o;for(int k=0;k<16;k++)for(int j=0;j<MH;j++)w[k*MH+j]=(int)nearbyintf(q.w1[b][k][j]*64);o+=16*MH;int32_t z[32];for(int k=0;k<16;k++)z[k]=nearbyintf(p.b1[b][k]*8128.f);memcpy(o,z,64);o+=64;w=(int8_t*)o;for(int k=0;k<32;k++)for(int j=0;j<32;j++)w[k*32+j]=(int)nearbyintf(q.w2[b][k][j]*64);o+=1024;for(int k=0;k<32;k++)z[k]=nearbyintf(p.b2[b][k]*8128.f);memcpy(o,z,128);o+=128;int16_t h[32];for(int k=0;k<32;k++)h[k]=nearbyintf(p.w3[b][k]*1024.f);memcpy(o,h,64);o+=64;z[0]=nearbyint((double)p.b3[b]*127*1024);memcpy(o,z,4);o+=4;}
  f=fopen(v[2],"wb");fwrite(W,1,fn,f);fclose(f);return 0;}
