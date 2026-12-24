#!/bin/sh
# A UCI session with four threads: stop, ponder-free clocks, quit in the middle of a search.
(
  printf 'uci\nsetoption name Hash value 256\nsetoption name Threads value 4\nisready\nucinewgame\nposition startpos\neval\ngo infinite\n'
  sleep 2; echo stop; sleep 1
  printf 'position startpos moves e2e4\ngo wtime 3000 btime 3000 winc 100 binc 100\n'; sleep 2
  printf 'setoption name Threads value 2\nsetoption name Hash value 64\nposition startpos moves e2e4 e7e5\ngo movetime 300\n'; sleep 2
  echo 'go infinite'; sleep 1; echo quit
) | "$@" | grep -v '^option\|^info depth'
echo "UCI ended"
