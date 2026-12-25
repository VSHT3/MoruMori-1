// mini.c: train.py's SparseNet in the small (no threat rows), one thread, for counting what a trainer does with label noise. StudentMind.
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <math.h>
#include <fcntl.h>
#include <unistd.h>
#include <time.h>
#include <sys/mman.h>
#include <sys/stat.h>
#ifndef H
#define H 64
#endif
#define h2 (H/2)
#define KB 8
#define A64 __attribute__((aligned(64)))
typedef uint64_t U; typedef uint8_t u8;
#define SQ (8128.f*8128.f/524288.f/127.f)
typedef struct { float sh[768][H], own[KB*768][H], fb[H], w1[8][16][H], b1[8][16], w2[8][32][32], b2[8][32], w3[8][32], b3[8]; } P;
#define NP ((long)(sizeof(P)/4))
#define HEAD0 ((long)(offsetof(P,w1)/4))
#include <stddef.h>
static float W[KB*768][H] A64;
static const int KM[32]={0,1,2,3,4,4,5,5,6,6,6,6,6,6,6,6,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7};
static U rs; static inline U rnd(void){rs^=rs<<13;rs^=rs>>7;rs^=rs<<17;return rs*2685821657736338717ull;} static float un(void){return (rnd()>>40)/16777216.f;}
static int feats(const u8*r,int ix[2][32],int*bk){U occ;memcpy(&occ,r,8);int stm=r[27]&1,ks[2]={r[28],r[29]},n=0,fl[2],kb[2];
  for(int v=0;v<2;v++){int p=stm^v,k=ks[p]^(p*56),m=(k&7)>=4?7:0;k^=m;fl[v]=p*56|m;kb[v]=KM[(k>>3)*4+(k&7)]*768;}
  for(U o=occ;o;n++,o&=o-1){int s=__builtin_ctzll(o),c=(r[8+n/2]>>(4*(n&1)))&15,t=c%6,cc=c/6;for(int v=0;v<2;v++)ix[v][n]=kb[v]+(cc^stm^v)*384+t*64+(s^fl[v]);}
  int b=(n-2)/4;*bk=b>7?7:b;return n;}
typedef struct {float a[2][H],x[H],y1[16],x2[32],y2[32],c2[32];} F;
static inline float cl(float x){return x<0?0:x>1?1:x;}
static inline float fwd(const P*p,const float (*T)[H],int n,int ix[2][32],int b,F*f){
  for(int v=0;v<2;v++){float*a=f->a[v];memcpy(a,p->fb,sizeof p->fb);for(int i=0;i<n;i++){const float*w=T[ix[v][i]];for(int j=0;j<H;j++)a[j]+=w[j];}for(int j=0;j<h2;j++)f->x[v*h2+j]=cl(a[j])*cl(a[j+h2]);}
  for(int k=0;k<16;k++){float s=0;const float*w=p->w1[b][k];for(int j=0;j<H;j++)s+=w[j]*f->x[j];s+=p->b1[b][k];f->y1[k]=s;float q=s*s*SQ;f->x2[k]=q>1?1:q;f->x2[16+k]=cl(s);}
  float o=p->b3[b]+f->y1[15];for(int k=0;k<32;k++){float s=0;const float*w=p->w2[b][k];for(int j=0;j<32;j++)s+=w[j]*f->x2[j];s+=p->b2[b][k];f->y2[k]=s;f->c2[k]=cl(s);o+=f->c2[k]*p->w3[b][k];}return o;}
static inline void bwd(const P*p,P*g,int n,int ix[2][32],int b,const F*f,float e,float sp){
  float gy[32],gx2[32]={0},g1[16],gx[H];
  for(int k=0;k<32;k++){g->w3[b][k]+=e*f->c2[k];gy[k]=(f->y2[k]>=0&&f->y2[k]<=1)?e*p->w3[b][k]:0;} g->b3[b]+=e;
  for(int k=0;k<32;k++){float q=gy[k];if(q==0)continue;g->b2[b][k]+=q;for(int j=0;j<32;j++){g->w2[b][k][j]+=q*f->x2[j];gx2[j]+=q*p->w2[b][k][j];}}
  for(int k=0;k<16;k++){float y=f->y1[k];g1[k]=(y*y*SQ<=1?gx2[k]*2*y*SQ:0)+((y>=0&&y<=1)?gx2[16+k]:0);} g1[15]+=e;
  for(int j=0;j<H;j++)gx[j]=sp;
  for(int k=0;k<16;k++){float q=g1[k];g->b1[b][k]+=q;float*gw=g->w1[b][k];const float*w=p->w1[b][k];for(int j=0;j<H;j++){gw[j]+=q*f->x[j];gx[j]+=q*w[j];}}
  for(int v=0;v<2;v++){float ga[H] A64;const float*a=f->a[v];for(int j=0;j<h2;j++){float s=a[j],t=a[j+h2],q=gx[v*h2+j];ga[j]=(s>=0&&s<=1)?q*cl(t):0;ga[j+h2]=(t>=0&&t<=1)?q*cl(s):0;}
    for(int j=0;j<H;j++)g->fb[j]+=ga[j];for(int i=0;i<n;i++){float*w=g->own[ix[v][i]];for(int j=0;j<H;j++)w[j]+=ga[j];}}}
static void table(const P*p,float (*T)[H]){for(int k=0;k<KB;k++)for(int i=0;i<768;i++)for(int j=0;j<H;j++)T[k*768+i][j]=p->own[k*768+i][j]+p->sh[i][j];}
static void*map(const char*f,long*n){int fd=open(f,O_RDONLY);struct stat s;if(fd<0||fstat(fd,&s)){perror(f);exit(2);}*n=s.st_size;return mmap(0,s.st_size,PROT_READ,MAP_SHARED,fd,0);}
static P*neu(void){P*p=aligned_alloc(2<<20,(sizeof(P)+(2<<20)-1)>>21<<21);madvise(p,sizeof(P),MADV_HUGEPAGE);memset(p,0,sizeof(P));return p;}
static const char*opt(int c,char**v,const char*k,const char*d){for(int i=1;i+1<c;i+=2)if(!strcmp(v[i],k))return v[i+1];return d;}
#define OF(k,d) atof(opt(c,v,k,d))
static void judge(const P*p,const u8*R,const float*T,long n,const char*out,const char*tag,char*line){static float Q[KB*768][H];table(p,Q);float*o=malloc(n*4);double e=0;for(long i=0;i<n;i++){int ix[2][32],b;F f;int m=feats(R+32*i,ix,&b);o[i]=1/(1+expf(-fwd(p,Q,m,ix,b,&f)));double d=o[i]-T[i];e+=d*d;}
  char fn[600];snprintf(fn,600,"%s.%s.f32",out,tag);FILE*w=fopen(fn,"wb");fwrite(o,4,n,w);fclose(w);free(o);sprintf(line+strlen(line)," %s %.1f",tag,1e5*e/n);}
int main(int c,char**v){
  const char*rows=opt(c,v,"rows","rows.bin"),*held=opt(c,v,"held","held.bin"),*out=opt(c,v,"out","x"),*tf=opt(c,v,"t","T.f32"),*zf=opt(c,v,"z","Z.f32"),*ht=opt(c,v,"ht","heldT.f32"),*af=opt(c,v,"aux",""),*from=opt(c,v,"from",""),*save=opt(c,v,"save",""),*nbf=opt(c,v,"next","");
  long nb,x;const u8*R=map(rows,&nb);nb/=32;const float*T=map(tf,&x),*Z=map(zf,&x),*A=*af?map(af,&x):0;const char*pf=opt(c,v,"prob","");const float*PR=*pf?map(pf,&x):0;const u8*NX=*nbf?map(nbf,&x):0;const char*wf=opt(c,v,"wt","");const float*WT=*wf?map(wf,&x):0;long nh;const u8*RH=map(held,&nh);nh/=32;const float*TH=map(ht,&x);
  long first=OF("first","0"),n=OF("n","32e6"),B=OF("batch","4096");if(first+n>nb)exit(3);
  double ep=OF("epochs","1"),lr=OF("lr","2e-3"),lh=OF("lrhead","0.8"),wd=OF("wd","0.1"),wdh=OF("wdhead","-1"),noise=OF("noise","0.7"),b1=OF("b1","0.9"),be2=OF("b2","0.999"),fall=OF("fall","1"),hold=OF("hold","0"),fl=OF("floor","0.0015"),sp=OF("sparsity","0.01"),mix=OF("mix","0"),wdend=OF("wdend","-1"),wdfrom=OF("wdfrom","0.5"),selfm=OF("self","0"),sfrom=OF("sfrom","0.3"),semah=OF("shor","1000"),eps=OF("eps","1e-8"),noise2=OF("noise2","-1"),nfrom=OF("nfrom","0.5");long seed=OF("seed","1"),L=OF("run","64");double phi=OF("phi","0"),mix1=OF("mixend","-1"),d1=OF("mfrom","0.5"),d2=OF("mto","0.5");if(L>64)exit(5);static F fs[64];static int ixs[64][2][32],bs[64],ks_[64];float es[64],ps[64],cs[64];
  if(wdh<0)wdh=wd; double tails[4]={OF("a1","0.5"),OF("a2","0.75"),OF("a3","0.9"),OF("a4","0.96")};
  P*p=neu(),*g=neu(),*m=neu(),*s=neu(),*av[4],*em=0;for(int k=0;k<4;k++)av[k]=neu();
  rs=seed*0x9E3779B97F4A7C15ull+77;for(int i=0;i<20;i++)rnd();
  for(int i=0;i<768;i++)for(int j=0;j<H;j++)p->sh[i][j]=.2f*un()-.1f; float bd=1/sqrtf(H);for(int b=0;b<8;b++){for(int k=0;k<16;k++)for(int j=0;j<H;j++)p->w1[b][k][j]=bd*(2*un()-1);for(int k=0;k<32;k++)for(int j=0;j<32;j++)p->w2[b][k][j]=(2*un()-1)/sqrtf(32);for(int j=0;j<32;j++)p->w3[b][j]=(2*un()-1)/sqrtf(32);}
  if(*from){FILE*f=fopen(from,"rb");if(!f||fread(p,sizeof(P),1,f)!=1)exit(4);fclose(f);}
  static float Q[KB*768][H] A64; if(selfm>0){em=neu();memcpy(em,p,sizeof(P));}
  double pm=0;if(PR){for(long i=0;i<n;i++)pm+=PR[first+i];pm/=n;}
  // order: runs of L rows, another permutation in every pass
  long nbl=n/L,steps=ep*n/B,at=nbl,bpb=B/L;uint32_t*per=malloc(nbl*4);for(long i=0;i<nbl;i++)per[i]=i; long cnt[4]={0};double tr=0;long trn=0;struct timespec t0,t1;clock_gettime(CLOCK_MONOTONIC,&t0);
  for(long st=0;st<steps;st++){
    double d=(double)st/steps,u=d<hold?0:(d-hold)/(1-hold),co=pow(.5*(1+cos(M_PI*u)),fall),l=lr*(fl+(1-fl)*co); float nz=(noise2>=0&&d>=nfrom)?noise2:noise; double wde=(wdend>=0&&d>=wdfrom)?wdend:wd,wdhe=(wdend>=0&&d>=wdfrom)?wdend:wdh;
    double mx=mix1<0||d<d1?mix:d>=d2?mix1:mix+(mix1-mix)*(d-d1)/(d2-d1);table(p,W);int sf=selfm>0&&d>=sfrom;if(sf&&st%8==0)table(em,Q);
    memset(g,0,sizeof(P));float spg=sp/(H*(float)B);
    if(PR){for(long got=0;got<B;){if(at>=nbl){for(long i=nbl-1;i>0;i--){long j=rnd()%(i+1);uint32_t t=per[i];per[i]=per[j];per[j]=t;}at=0;}long r0=first+(long)per[at++]*L;
      for(long i=r0;i<r0+L&&got<B;i++){if((rnd()>>40)/16777216.f>=PR[i])continue;got++;int ix[2][32],b;F f;int k=feats(R+32*i,ix,&b);float o=fwd(p,W,k,ix,b,&f),pr=1/(1+expf(-o)),t=T[i]+nz*(Z[i]-T[i]);if(A)t+=mx*(A[i]-t);float e=pr-t;tr+=e*e;trn++;bwd(p,g,k,ix,b,&f,2*e*pr*(1-pr)/B*pm/PR[i],spg);}}}
    else for(long q=0;q<bpb;q++){if(at>=nbl){for(long i=nbl-1;i>0;i--){long j=rnd()%(i+1);uint32_t t=per[i];per[i]=per[j];per[j]=t;}at=0;}long r0=first+(long)per[at++]*L;
      if(at<nbl)__builtin_prefetch(R+32*(first+(long)per[at]*L));
      for(int w=0;w<L;w++){long i=r0+w;F*f=fs+w;int k=ks_[w]=feats(R+32*i,ixs[w],bs+w);float o=fwd(p,W,k,ixs[w],bs[w],f),pr=ps[w]=1/(1+expf(-o)),t=T[i]+nz*(Z[i]-T[i]);if(A)t+=mx*(A[i]-t);if(sf){F f2;float y=1/(1+expf(-fwd(em,Q,k,ixs[w],bs[w],&f2)));t+=selfm*(y-t);}es[w]=pr-t;tr+=es[w]*es[w];trn++;cs[w]=0;}
      // White's view for the differences: the error changes its sign with the side to move
      for(int w=0;w<L;w++){int tie=phi>0&&w&&NX[r0+w];float sg=((R[32*(r0+w)+27]^(w?R[32*(r0+w-1)+27]:0))&1)?-1:1;if(!tie)cs[w]+=(1-phi*phi)*es[w];else{float q=es[w]-phi*sg*es[w-1];cs[w]+=q;cs[w-1]-=phi*sg*q;}}
      for(int w=0;w<L;w++)bwd(p,g,ks_[w],ixs[w],bs[w],fs+w,2*(WT?WT[r0+w]:1.f)*cs[w]*ps[w]*(1-ps[w])/B,spg);}
    for(int k=0;k<KB;k++)for(int i=0;i<768;i++)for(int j=0;j<H;j++)g->sh[i][j]+=g->own[k*768+i][j];
    float*pp=(float*)p,*gg=(float*)g,*mm=(float*)m,*ss=(float*)s; double c1=1-pow(b1,st+1),c2=1-pow(be2,st+1);
    for(int part=0;part<2;part++){long a=part?HEAD0:0,z=part?NP:HEAD0;float L=l*(part?lh:1),de=1-L*(part?wdhe:wde),B1=b1,B2=be2,s1=L/c1,i2=1/c2,ep_=eps;for(long i=a;i<z;i++){float G=gg[i];mm[i]=B1*mm[i]+(1-B1)*G;ss[i]=B2*ss[i]+(1-B2)*G*G;pp[i]=pp[i]*de-s1*mm[i]/(sqrtf(ss[i]*i2)+ep_);}}
    const float C=127.f/255,HC=127.f/64; for(int i=0;i<768;i++)for(int j=0;j<H;j++)p->sh[i][j]=fmaxf(-C,fminf(C,p->sh[i][j]));for(int k=0;k<KB;k++)for(int i=0;i<768;i++)for(int j=0;j<H;j++){float a=p->sh[i][j],o=p->own[k*768+i][j];p->own[k*768+i][j]=fmaxf(-C-a,fminf(C-a,o));}
    float*w=(float*)p->w1;for(long i=0;i<8*16*H;i++)w[i]=fmaxf(-HC,fminf(HC,w[i]));w=(float*)p->w2;for(long i=0;i<8*32*32;i++)w[i]=fmaxf(-HC,fminf(HC,w[i]));
    if(em){float r=1/fmin(semah,st+1.),*e=(float*)em;for(long i=0;i<NP;i++)e[i]+=r*(pp[i]-e[i]);}
    for(int k=0;k<4;k++)if(d>=tails[k]){float r=1.f/++cnt[k],*e=(float*)av[k];for(long i=0;i<NP;i++)e[i]+=r*(pp[i]-e[i]);}
  }
  clock_gettime(CLOCK_MONOTONIC,&t1);char line[2000];sprintf(line,"%s |",out);for(int i=1;i<c;i++)if(strcmp(v[i-(i%2==0)],"out"))sprintf(line+strlen(line)," %s",v[i]);
  sprintf(line+strlen(line)," | %ld steps %.0f s train %.1f |",steps,t1.tv_sec-t0.tv_sec+(t1.tv_nsec-t0.tv_nsec)*1e-9,1e5*tr/trn);
  judge(p,RH,TH,nh,out,"last",line);for(int k=0;k<4;k++)if(cnt[k]){char tg[8];sprintf(tg,"a%.0f",100*tails[k]);judge(av[k],RH,TH,nh,out,tg,line);}
  double sw=0;for(long i=0;i<HEAD0;i++)sw+=((float*)p)[i]*((float*)p)[i];int dead=0;(void)dead;sprintf(line+strlen(line)," | rms inputs %.4f\n",sqrt(sw/HEAD0));
  if(*save){FILE*f=fopen(save,"wb");fwrite(p,sizeof(P),1,f);fclose(f);}
  const char*lab=opt(c,v,"label","");if(*lab){table(p,W);FILE*f=fopen(lab,"wb");float*o=malloc(4<<20);for(long i=0;i<nb;){long k=0;for(;k<1<<20&&i<nb;k++,i++){int ix[2][32],b;F ff;int q=feats(R+32*i,ix,&b);o[k]=1/(1+expf(-fwd(p,W,q,ix,b,&ff)));}fwrite(o,4,k,f);}fclose(f);}
  FILE*f=fopen("log.txt","a");fputs(line,f);fclose(f);fputs(line,stdout);return 0;}
