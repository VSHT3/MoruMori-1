# job-depth.sh SET : nodes to depth 14 (320 positions) and 18 (100), this job's share
set -e
cargo build --release --features tune --target-dir target/tune 2>&1 | tail -1
target/tune/release/MoruMori-1 bench | tail -1
A="f_learn_sum=1 learn_scale=146 learn_shift=-8805"
B="f_learn_sum=1 f_learn_passed=1 learn_scale=134 learn_shift=-10660"
C="f_learn_sum=1 f_learn_passed=1 f_learn_vain=1 learn_scale=134 learn_shift=-4930"
D="f_learn_passed=1 learn_scale=123 learn_shift=-2500"
python3 tools-counts/depth.py positions/$1.txt 320 14 out/d14 "$A" "$B" "$C" "$D" "f_learn_sum=1"
python3 tools-counts/depth.py positions/$1.txt 100 18 out/d18 "$A" "$B" "$C" "$D" "f_learn_sum=1"
