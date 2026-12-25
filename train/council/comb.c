// comb: IN.bin WEIGHTS.txt(8 lines of n factors) OUT RAW... : the arm's answer = sum of factor[group] x raw, int16 (centipawns x 8), behind a 4096-byte header read from stdin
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
static void*mp(const char*p,size_t*n){struct stat s;int f=open(p,O_RDONLY);if(f<0||fstat(f,&s)){perror(p);exit(2);}*n=s.st_size;void*m=mmap(0,s.st_size,PROT_READ,MAP_SHARED,f,0);if(m==MAP_FAILED){perror(p);exit(2);}madvise(m,s.st_size,MADV_SEQUENTIAL);return m;}
int main(int c,char**v){int n=c-4;size_t b;const uint8_t*R=mp(v[1],&b);long rows=b/32;float w[8][16];FILE*f=fopen(v[2],"r");for(int k=0;k<8;k++)for(int i=0;i<n;i++)if(fscanf(f,"%f",&w[k][i])!=1)return 3;const int16_t*A[16];for(int i=0;i<n;i++){A[i]=mp(v[4+i],&b);if((long)b!=rows*2){printf("%s: %ld rows, not %ld\n",v[4+i],(long)b/2,rows);return 4;}}
 char hd[4096];if(fread(hd,1,4096,stdin)!=4096)return 5;char t[4096];snprintf(t,4096,"%s.part",v[3]);FILE*o=fopen(t,"wb");fwrite(hd,1,4096,o);enum{CH=1<<22};int16_t*O=malloc(CH*2);double s=0;long clip=0,cnt[8]={0};double ab[8]={0};
 for(long a=0;a<rows;a+=CH){long m=rows-a<CH?rows-a:CH;
  #pragma omp parallel for num_threads(8) reduction(+:clip,cnt[:8],ab[:8])
  for(long q=0;q<m;q++){uint64_t x;memcpy(&x,R+32*(a+q),8);int g=(__builtin_popcountll(x)-2)/4;g=g<0?0:g>7?7:g;float z=0;for(int i=0;i<n;i++)z+=w[g][i]*A[i][a+q];z=rintf(z);if(fabsf(z)>32767){clip++;z=z>0?32767:-32767;}O[q]=z;cnt[g]++;ab[g]+=fabsf(z)/8;}
  if(fwrite(O,2,m,o)!=(size_t)m){perror("write");return 6;}}
 if(fclose(o))return 7;rename(t,v[3]);printf("%s %ld rows clipped %ld, mean size by group",v[3],rows,clip);for(int k=0;k<8;k++)printf(" %.0f",ab[k]/(cnt[k]+1e-9));puts("");(void)s;}
