# job-match.sh NODES GAMES SEED NAME "opts": this job's share of a match of the tune build against itself
set -e
cargo build --release --features tune --target-dir target/tune 2>&1 | tail -1
target/tune/release/MoruMori-1 bench | tail -1
if [ ! -x target/fastchess ]; then
  curl -sL https://github.com/Disservin/fastchess/releases/download/v1.8.3-alpha/fastchess-linux-x86-64.tar | tar x -C target
  cp target/fastchess-linux-x86-64/fastchess target/fastchess
fi
FASTCHESS=target/fastchess python3 tools-counts/match.py $1 $2 $3 out/$4 "$5"
