"""Put a small network at the end of a network file, for an engine that has both
(src/nnue_small.rs), or take it off again.

    python3 train/small.py nets/large.nnue small.nnue 12 nets/both.nnue
    python3 train/small.py nets/both.nnue nets/large.nnue

The number is the border: from so many men downwards the small one plays. The
file is the large network's with bit 12 of header word 13 set, then the small
network's own file, its bytes and the border (two words).
"""

import struct
import sys

WORD13 = 4 + 4 * 13
FLAG = 1 << 12


def words(net):
    assert net[:4] == b"MGNA", "not a network file"
    return struct.unpack_from("<15I", net, 4)


def join(large, small, border):
    w, s = words(large), words(small)
    assert w[0] == 3 and w[13] & 0xFF == 2 and not w[13] & FLAG, "the large network needs threat rows and no small one yet"
    assert s[0] == 3 and s[13] == 0 and s[1] % 128 == 0, "the small network must be format 3 without threat rows, 128 k wide"
    assert 2 <= border <= 32, "border is a number of men"
    head = large[:WORD13] + struct.pack("<I", w[13] | FLAG) + large[WORD13 + 4 :]
    return head + small + struct.pack("<2I", len(small), border)


def part(both):
    w = words(both)
    assert w[13] & FLAG, "there is no small network in this file"
    size, _ = struct.unpack("<2I", both[-8:])
    return both[:WORD13] + struct.pack("<I", w[13] ^ FLAG) + both[WORD13 + 4 : -8 - size]


if __name__ == "__main__":
    a = sys.argv[1:]
    read = lambda path: open(path, "rb").read()
    if len(a) == 4:
        large, out = read(a[0]), join(read(a[0]), read(a[1]), int(a[2]))
        assert part(out) == large
        open(a[3], "wb").write(out)
    elif len(a) == 2:
        open(a[1], "wb").write(part(read(a[0])))
    else:
        sys.exit(__doc__)
