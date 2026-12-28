#!/bin/bash
# eval_thrift_morning.sh tests|price|games: what is worth its time once nimue is free again.
#   tests  about 8 minutes: both commits of speed/eval-thrift, plain and with options
#   price  about 75 minutes, 4 processes: the exact step and the guess, 24 orders of the functions each, whole games
#   games  about 4 hours, 4 processes: the guess on against off, 50,000 nodes a move, 3,000 pairs of book v5, read ONCE at the end
# Lines, set before any game: f_e_guess is out if it saves under 3% of the time a node in whole games, or reads below -10 Elo here.
cd ~/evalthrift || exit 1
fresh() { git -C src fetch -q && git -C srcg checkout -q src/params.rs && git -C srcg checkout -q origin/speed/eval-thrift; }
case ${1:-} in
tests)
  fresh; cd srcg || exit 1
  for f in "" "--features tune"; do
    RUSTFLAGS="-C target-cpu=native" nice -n 22 taskset -c 12-31 cargo test --release -j 4 $f --target-dir ../t-test -- --test-threads 4 2>&1 | grep "test result\|FAILED\|panicked"
  done
  ;;
price)
  fresh; git -C srcp checkout -q origin/count/passes
  export RUSTFLAGS="-C target-cpu=native -C linker=$HOME/evalthrift/wrap.sh" LAYOUTS=24
  for side in off:0 on:1; do
    n=${side%%:*}
    sed -i "s/f_e_guess = [01],/f_e_guess = ${side##*:},/" srcg/src/params.rs
    (cd srcg && touch src/main.rs build.rs && OUT=$HOME/evalthrift/lay/$n nice -n 22 taskset -c 12-31 cargo build --release -j 4 --target-dir ../t-lay-$n)
  done
  git -C srcg checkout -q src/params.rs
  # 1276886 three times, and on: 1094243
  for x in base-1 new-1 off-1 on-1; do echo "$x $(nice -n 22 taskset -c 16-31 lay/$x bench | tail -1)"; done
  # Large pages for nobody, so that all have equally many; a build beside itself has to read 0.
  export PAGES=none
  nice -n 22 python3 srcp/scripts/race_layouts.py lay base new 24 1800 28,29 > price-exact.txt &
  nice -n 22 python3 srcp/scripts/race_layouts.py lay off on 24 1800 30,31 > price-guess.txt
  wait
  nice -n 22 python3 srcp/scripts/race_layouts.py lay off on 24 1800 28,29,30,31 1000000 > price-guess-1m.txt
  cat price-exact.txt price-guess.txt price-guess-1m.txt
  ;;
games)
  mkdir -p m && cd m || exit 1
  nice -n 22 fastchess -engine cmd=$HOME/evalthrift/bin/on name=on -engine cmd=$HOME/evalthrift/bin/off name=off \
    -each nodes=50000 option.Hash=32 option.Threads=1 -openings file=$HOME/evalthrift/src/books/MoruMori-v5.epd format=epd order=random -srand 20271228 \
    -games 2 -rounds 3000 -repeat -concurrency 4 -use-affinity 28,29,30,31 -resign movecount=3 score=600 -draw movenumber=34 movecount=8 score=20 \
    -ratinginterval 6000 -recover -pgnout file=guess50k.pgn append=true > guess50k.log 2>&1
  tail -12 guess50k.log
  ;;
*) echo "tests, price or games"; exit 1 ;;
esac
