// cure.c IN.bin LABEL.mean W.txt OUT.mean NORM(0: only print sizes, else file) : a label times a size by KIND of position. W.txt: 14 lines of 10 entries (kinds of InputMind's table), factor = 1 + their sum, held to 0.3 .. 1.6; then one factor a
// piece group, so that the mean size of the labels by number of men stays exactly what it was. The order of positions of one kind and number of men cannot change. AdvantageLab
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <math.h>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <omp.h>
typedef uint64_t U; typedef uint8_t u8;
#include "fam.h"
static int far(U p){return p?(63-__builtin_clzll(p))>>3:0;}
static double W[14][10],nf[8];
static void kinds(const u8*e,int plus,u8*k){U occ,bb[12]={0};memcpy(&occ,e,8);int j=0;for(U y=occ;y;j++,y&=y-1)bb[(e[8+j/2]>>(4*(j&1)))&15]|=y&-y;int s=e[27]&1;V a;view(bb,plus?s:s^1,&a);const U*u=a.u,*t=a.t;
  k[1]=(u[4]!=0)+2*(t[4]!=0);int L=PC((u[0]<<8)&t[0]);k[2]=L==0?0:L<3?1:L==3?2:L==4?3:4;
  int um=PC(u[1]|u[2]),tm=PC(t[1]|t[2]),ur=PC(u[3]),tr=PC(t[3]),uq=PC(u[4]),tq=PC(t[4]);
  k[3]=!(um+tm+ur+tr+uq+tq)?1:(!(um+tm+uq+tq)&&ur==1&&tr==1)?2:(!(um+tm+uq+tq)&&ur==2&&tr==2)?3:(!(ur+tr+uq+tq)&&um==1&&tm==1)?4:(!(ur+tr+uq+tq)&&um&&tm)?5:(!(um+tm+ur+tr)&&uq&&tq)?6:(!(uq+tq)&&ur==1&&tr==1&&um==1&&tm==1)?7:(!(uq+tq)&&(ur+um)&&(tr+tm))?8:(uq+tq)?9:0;
  const U LT=0x55aa55aa55aa55aaull;int ob=PC(u[2])==1&&PC(t[2])==1&&((u[2]&LT)!=0)!=((t[2]&LT)!=0);k[4]=!ob?0:(um==1&&tm==1&&!(ur+tr+uq+tq))?1:2;
  U P=u[0]|t[0],Q=0x0f0f0f0f0f0f0f0full;k[5]=!P?2:((P&Q)&&(P&~Q))?0:1;int up=PC(a.up),tp=PC(a.tp);k[6]=up>2?2:up;k[7]=tp>2?2:tp;int fu=far(a.up),ft=far(fl(a.tp));k[8]=!a.up?0:fu<=3?1:fu-2;k[9]=!a.tp?0:ft<=3?1:ft-2;
  k[10]=(uq==tq&&ur-tr==1&&tm-um==1)?1:(uq==tq&&tr-ur==1&&um-tm==1)?2:0;int d=PC(u[0])-PC(t[0])+3*(um-tm)+5*(ur-tr)+9*(uq-tq);k[11]=d<0?0:d==0?1:d==1?2:d==2?3:d<5?4:5;int np=PC(P);k[12]=np<=2?0:np<=5?1:np<=9?2:np<=13?3:4;
  k[13]=uq&&tq&&(((a.ku&7)<3&&(a.kt&7)>4)||((a.ku&7)>4&&(a.kt&7)<3));k[14]=(PC(u[2])>1&&PC(t[2])<2)?1:(PC(t[2])>1&&PC(u[2])<2)?2:0;}
static double fac(const u8*e,int x){u8 k[16];U o;memcpy(&o,e,8);if(!o)return 1;kinds(e,x>=0,k);double f=1;for(int i=0;i<14;i++)f+=W[i][k[i+1]];return f<.3?.3:f>1.6?1.6:f;}
static int grp(const u8*e){U o;memcpy(&o,e,8);int g=(PC(o)-2)/4;return g<0?0:g>7?7:g;}
static void*mp(const char*p,size_t*n){struct stat s;int f=open(p,O_RDONLY);if(f<0||fstat(f,&s)){perror(p);exit(2);}*n=s.st_size;void*m=mmap(0,s.st_size,PROT_READ,MAP_SHARED,f,0);if(m==MAP_FAILED){perror(p);exit(2);}madvise(m,s.st_size,MADV_SEQUENTIAL);return m;}
int main(int c,char**v){if(c<6)return 1;init();size_t b,l;const u8*R=mp(v[1],&b),*M=mp(v[2],&l);long n=b/32;if((long)l!=4096+2*n){puts("label and rows do not fit");return 3;}const int16_t*A=(const int16_t*)(M+4096);FILE*f=fopen(v[3],"r");for(int i=0;i<14;i++)for(int j=0;j<10;j++)if(fscanf(f,"%lf",&W[i][j])!=1)return 4;fclose(f);
  if(v[5][0]=='0'){double s0[8]={0},s1[8]={0};
    #pragma omp parallel for reduction(+:s0[:8],s1[:8])
    for(long i=0;i<n;i+=64){int x=A[i];if(x==-32768)continue;int g=grp(R+32*i);s0[g]+=abs(x);s1[g]+=abs(x)*fac(R+32*i,x);}
    for(int g=0;g<8;g++)printf("%.0f %.0f\n",s0[g],s1[g]);return 0;}
  f=fopen(v[5],"r");for(int g=0;g<8;g++)if(fscanf(f,"%lf",nf+g)!=1)return 5;fclose(f);
  char hd[4096];if(fread(hd,1,4096,stdin)!=4096)return 6;char t[4096];snprintf(t,4096,"%s.part",v[4]);FILE*o=fopen(t,"wb");if(!o){perror(t);return 7;}fwrite(hd,1,4096,o);enum{CH=1<<22};int16_t*O=malloc(CH*2);long clip=0;double d2=0;
  for(long s=0;s<n;s+=CH){long m=n-s<CH?n-s:CH;
    #pragma omp parallel for schedule(static) reduction(+:clip,d2)
    for(long i=0;i<m;i++){int x=A[s+i];if(x==-32768){O[i]=x;continue;}const u8*e=R+32*(s+i);double z=rint(x*fac(e,x)*nf[grp(e)]);if(fabs(z)>32767){clip++;z=z>0?32767:-32767;}O[i]=z;double p=1/(1+exp(-x/3200.))-1/(1+exp(-z/3200.));d2+=p*p;}
    if(fwrite(O,2,m,o)!=(size_t)m){perror("write");return 8;}}
  if(fclose(o))return 9;rename(t,v[4]);printf("%s %ld rows, clipped %ld, moved %.1f units from the label (K 400)\n",v[4],n,clip,1e5*d2/n);return 0;}
