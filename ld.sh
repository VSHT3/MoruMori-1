#!/bin/bash
# links the program four times, its functions in four random orders: what a build owes to their places is averaged out
out=; prev=; for a in "$@"; do [ "$prev" = -o ] && out=$a; prev=$a; done
if [[ "$out" == */MoruMori* && -n "$OUTS" ]]; then
  for k in 1 2 3 4; do clang -fuse-ld=lld "$@" -Wl,--shuffle-sections='.text*'=$k -o "$OUTS@$k" & done; wait
fi
exec clang -fuse-ld=lld "$@"
