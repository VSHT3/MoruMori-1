cargo build --release 2>&1 | tail -1
B=target/release/MoruMori-1
$B bench | tail -1
time $B count games books/MoruMori-v4.epd 0 20 60 5000 g.txt
wc g.txt
for s in a b; do
LANES="$(cat lanes-$s.txt)" BUDGET=240 RATE=1 LRATE=1 $B count shadow g.txt 1000000 out/$s
ls -l out
done
