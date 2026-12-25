# games.sh THREADS ROUNDS SEED TASKSET ARMS... : each arm against T of the same seed, fixed nodes
cd $(dirname $0); T=$1; N=$2; S=$3; C=$4; shift 4; mkdir -p g w; ulimit -n 65536 2>/dev/null
wrap(){ printf '#!/bin/bash\nexport MORUMORI_MINI=%s/%s-%s.pup\nexec %s/play\n' "$PWD" $1 $S "$PWD" > w/$1-$S; chmod +x w/$1-$S; }
B=${BASE:-T}; wrap $B
for a in "$@"; do wrap $a; mkdir -p g/$a-$B-$S; (cd g/$a-$B-$S; nice -n 8 taskset -c $C ../../fastchess -engine cmd=../../w/$a-$S name=$a -engine cmd=../../w/$B-$S name=$B -each nodes=${NODES:-4000} option.Hash=8 option.Threads=1 -openings file=../../book.epd format=epd order=random -srand 7$S -games 2 -rounds $N -repeat -resign movecount=3 score=600 -draw movenumber=34 movecount=8 score=20 -concurrency $T -recover -ratinginterval 0 > log 2>&1; rm -f config.json); echo "$a-$B-$S $(grep -E '^(Elo|Games|Ptnml)' g/$a-$B-$S/log | tail -3 | tr '\n' ' ')" >> games.txt; tail -1 games.txt; done
