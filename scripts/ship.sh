#!/bin/sh
# Copy this checkout to nimue:longthink/$1, build it there on cores 8 to 15, print its bench.
cd "$(dirname "$0")/.." && rsync -a --exclude target --exclude .git --exclude data --exclude .venv \
  --exclude nets/archive --exclude nets/cand --exclude 'nets/*.pt' --exclude 'nets/d15*' --exclude 'nets/sw*' ./ nimue:longthink/$1/ &&
  ssh nimue "cd ~/longthink/$1 && taskset -c 8-15 nice -n 19 cargo build --release $2 2>&1 | grep -E '^error|^warning|-->|Finished' -A6 | head -80; taskset -c 14 target/release/MoruMori-1 bench | tail -1"
