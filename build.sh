#!/bin/bash
# build.sh LIST: lines "name source on shadow"; source = a directory under src/
root=$PWD; mkdir -p bin tgt; chmod +x ld.sh
one() { cd $root/src/$2 && LE_ON=$3 LE_SH=$4 OUTS=$root/bin/$1 RUSTFLAGS="-C target-cpu=x86-64-v3 -C linker=$root/ld.sh -C linker-flavor=gcc" cargo build --release --locked --target-dir $root/tgt/$1 2>&1 | { grep -E "^error" -A5 || true; }; rm -rf $root/tgt/$1; }
export -f one; export root
grep -v '^#' $1 | xargs -P ${P:-4} -L1 bash -c 'one $0 $1 $2 $3'
for b in $(ls bin/*@1); do echo "$(basename $b) $($b bench | tail -1 | cut -d' ' -f1,2)"; done
