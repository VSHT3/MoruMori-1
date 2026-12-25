#!/bin/bash
# mk7.sh (AdvantageLab): the label files of arm "leafkind": council arm 4's label times a size by kind of position, fitted on RESULTS of 100,000 leaves of our own search trees played out. Size by men stays that of arm 4.
# 2.4 GB beside the rows, no copy of a row. Six threads, about a minute a file.
export OMP_NUM_THREADS=6; R=${ROWS:-rows}; W=W7.txt; : > norm7.raw
for f in s0p0 s0p1 s0p2 s1p0 s1p1 s1p2 s2p0 s2p1 s2p2; do ./curec $R/$f.bin $R/$f.bin.arm4 $W - 0 >> norm7.raw || exit 1; done
awk '{a[(NR-1)%8]+=$1;b[(NR-1)%8]+=$2} END{for(i=0;i<8;i++)printf("%.6f\n",(b[i]>0?a[i]/b[i]:1))}' norm7.raw > norm7.txt; echo "size by men given back: $(tr '\n' ' ' < norm7.txt)"
for f in s0p0 s0p1 s0p2 s1p0 s1p1 s1p2 s2p0 s2p1 s2p2; do
  python3 - $f <<'E' | ./curec $R/$f.bin $R/$f.bin.arm4 $W $R/$f.bin.leafkind norm7.txt || exit 1
import sys,json,hashlib
h=open('%s/%s.bin.arm4'%(__import__('os').environ.get('ROWS','rows'),sys.argv[1]),'rb').read(4096); i=json.loads(h[8:].decode().strip(' \0')); i['arm']='leafkind'; i['factors']='advantagelab/W7.txt'; i['id']=hashlib.sha256(open('W7.txt','rb').read()+open('norm7.txt','rb').read()+i['id'].encode()).hexdigest()[:16]; b=b'MMEAN001'+json.dumps(i).encode(); assert len(b)<=4096; sys.stdout.buffer.write(b.ljust(4096))
E
done; touch $R/leafkind.go; ls -la $R/*.leafkind | awk '{s+=$5} END{print NR" files, "s" bytes"}'
