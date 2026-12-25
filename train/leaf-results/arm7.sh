#!/bin/bash
# arm "leafkind" (AdvantageLab, 25 December 2026). NOT started. About 14 minutes of an 8 GB card.
# One net in the form of council-arm4: same 1.23 billion rows, order, seed, steps; the one change is the label (.leafkind for .arm4). Its partner council-arm4 stands trained.
export PYTHONUNBUFFERED=1 PYTORCH_CUDA_ALLOC_CONF=expandable_segments:True TRITON_DEFAULT_FP_FUSION=1; S=${SEED:-1}; N=leafkind$([ $S = 1 ] || echo -s$S)
[ -e rows/leafkind.go ] || { echo "no labels: run mk7.sh first"; exit 1; }
R=; [ -e out/$N.ckpt ] && R="--resume out/$N.ckpt"
nice -n 5 taskset -c 0-2 python3 train/train.py --out out/$N.nnue --data rows/s?p?.bin --target-files .leafkind --teacher-weight 1.0 --wdl 0 --pawn-pairs --arch sparse --hidden 768 --king-buckets 8 --shared-inputs --threats --threat-hidden 192 --lookahead 0 --trust-results --held-out 200000 --pin-data pin-reference.bin --engine none --steps 72588 --epochs 1 --revive 3 --checkpoint-minutes 5 --seed $S --lr 2e-3 --lr-head 0.8 --sparsity 0.01 --qat 0.1 --chunk 32000000 $R >> out/$N.log 2>&1 && touch out/$N.ok
