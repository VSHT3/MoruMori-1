// kinds2.c ROWS.bin SCORE.i16 OUT.u8 : 16 bytes a row, the kind of position seen from the side the score calls ahead (score: side to move's view; 0 counts for the mover). InputMind
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <math.h>
#include <omp.h>
typedef uint64_t U; typedef uint8_t u8;
#include "fam.h"
static void*slurp(const char*p,long*n){FILE*f=fopen(p,"rb");if(!f){perror(p);exit(2);}fseek(f,0,2);*n=ftell(f);rewind(f);void*b=malloc(*n);if(fread(b,1,*n,f)!=(size_t)*n)exit(3);fclose(f);return b;}
static int far(U p){return p?(63-__builtin_clzll(p))>>3:0;} // rank index of the furthest, going up
int main(int c,char**v){init();long sz;u8*R=slurp(v[1],&sz);long n=sz/32;int16_t*x=slurp(v[2],&sz);u8*o=calloc(n,16);
 #pragma omp parallel for schedule(static)
 for(long i=0;i<n;i++){const u8*e=R+32*i;U occ,bb[12]={0};memcpy(&occ,e,8);int j=0;for(U y=occ;y;j++,y&=y-1)bb[(e[8+j/2]>>(4*(j&1)))&15]|=y&-y;int s=e[27]&1;V a;view(bb,x[i]>=0?s:s^1,&a);const U*u=a.u,*t=a.t;u8*k=o+16*i;int men=PC(occ);
  k[0]=men<=10?0:men<=16?1:men<=24?2:3;k[1]=(u[4]!=0)+2*(t[4]!=0);int L=PC((u[0]<<8)&t[0]);k[2]=L==0?0:L<3?1:L==3?2:L==4?3:4;
  int um=PC(u[1]|u[2]),tm=PC(t[1]|t[2]),ur=PC(u[3]),tr=PC(t[3]),uq=PC(u[4]),tq=PC(t[4]);
  k[3]=!(um+tm+ur+tr+uq+tq)?1:(!(um+tm+uq+tq)&&ur==1&&tr==1)?2:(!(um+tm+uq+tq)&&ur==2&&tr==2)?3:(!(ur+tr+uq+tq)&&um==1&&tm==1)?4:(!(ur+tr+uq+tq)&&um&&tm)?5:(!(um+tm+ur+tr)&&uq&&tq)?6:(!(uq+tq)&&ur==1&&tr==1&&um==1&&tm==1)?7:(!(uq+tq)&&(ur+um)&&(tr+tm))?8:(uq+tq)?9:0;
  const U LT=0x55aa55aa55aa55aaull;int ob=PC(u[2])==1&&PC(t[2])==1&&((u[2]&LT)!=0)!=((t[2]&LT)!=0);k[4]=!ob?0:(um==1&&tm==1&&!(ur+tr+uq+tq))?1:2;
  U P=u[0]|t[0],W=0x0f0f0f0f0f0f0f0full;k[5]=!P?2:((P&W)&&(P&~W))?0:1;int up=PC(a.up),tp=PC(a.tp);k[6]=up>2?2:up;k[7]=tp>2?2:tp;int fu=far(a.up),ft=far(fl(a.tp));k[8]=!a.up?0:fu<=3?1:fu-2;k[9]=!a.tp?0:ft<=3?1:ft-2; // 1: to its 4th rank, 2 5th, 3 6th, 4 7th
  k[10]=(uq==tq&&ur-tr==1&&tm-um==1)?1:(uq==tq&&tr-ur==1&&um-tm==1)?2:0;int d=PC(u[0])-PC(t[0])+3*(um-tm)+5*(ur-tr)+9*(uq-tq);k[11]=d<0?0:d==0?1:d==1?2:d==2?3:d<5?4:5;int np=PC(P);k[12]=np<=2?0:np<=5?1:np<=9?2:np<=13?3:4;
  k[13]=uq&&tq&&(((a.ku&7)<3&&(a.kt&7)>4)||((a.ku&7)>4&&(a.kt&7)<3));k[14]=(PC(u[2])>1&&PC(t[2])<2)?1:(PC(t[2])>1&&PC(u[2])<2)?2:0;k[15]=0;}
 FILE*f=fopen(v[3],"wb");fwrite(o,16,n,f);fclose(f);return 0;}
