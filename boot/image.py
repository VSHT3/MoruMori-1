#!/usr/bin/env python3
"""image.py OUT.img PATH=FILE ...

Writes a picture of a USB stick: a partition table with one FAT32 partition
that holds the files. It writes an ordinary file and refuses anything else.
Only what the firmware needs is there: short names (8.3), folders, no clock.
"""
import os
import stat
import struct
import sys

SECTOR = 512
START = 2048  # the partition begins at 1 MiB
RESERVED = 32
SMALLEST = 65600  # fewer clusters would make it FAT16


def short(name):
    base, _, ext = name.upper().partition(".")
    assert 0 < len(base) <= 8 and len(ext) <= 3, f"{name}: not a short name"
    return base.ljust(8).encode() + ext.ljust(3).encode()


def main():
    out, files = sys.argv[1], [a.split("=", 1) for a in sys.argv[2:]]
    if os.path.exists(out) and not stat.S_ISREG(os.stat(out).st_mode):
        sys.exit(f"{out} is not an ordinary file: this program never writes to a device")

    # The tree of folders; a file is its bytes.
    root = {}
    for path, file in files:
        *folders, name = path.split("/")
        at = root
        for f in folders:
            at = at.setdefault(f, {})
        with open(file, "rb") as f:
            at[name] = f.read()

    # Cluster 2 is the first one; a cluster is one sector. A chain is a run.
    fat, data = [0x0FFFFFF8, 0x0FFFFFFF], []

    def room(count):
        first = len(fat)
        fat.extend(range(first + 1, first + count))
        fat.append(0x0FFFFFFF)
        data.extend([b""] * count)
        return first

    def entry(name, attribute, cluster, size):
        date = (2026 - 1980) << 9 | 12 << 5 | 24
        return struct.pack("<11sBBBHHHHHHHI", name, attribute, 0, 0, 0, date, date, cluster >> 16, 0, date,
                           cluster & 0xFFFF, size)

    def store(first, content):
        for i in range(0, len(content), SECTOR):
            data[first - 2 + i // SECTOR] = content[i:i + SECTOR]

    def folder(tree, parent):
        entries = len(tree) + (1 if parent is None else 2)
        me = room(-(-entries * 32 // SECTOR))
        if parent is None:
            made = [entry(b"MORUMORI   ", 0x08, 0, 0)]
        else:
            made = [entry(b".          ", 0x10, me, 0), entry(b"..         ", 0x10, parent, 0)]
        for name, what in tree.items():
            if isinstance(what, dict):
                # The root counts as 0 in the entry of its child's parent.
                made.append(entry(short(name), 0x10, folder(what, 0 if parent is None else me), 0))
            else:
                first = room(max(1, -(-len(what) // SECTOR)))
                store(first, what)
                made.append(entry(short(name), 0x20, first, len(what)))
        store(me, b"".join(made))
        return me

    root_at = folder(root, None)
    used = len(data)
    clusters = max(SMALLEST, used + 2048)
    fat_sectors = -(-(clusters + 2) * 4 // SECTOR)
    total = RESERVED + 2 * fat_sectors + clusters

    boot = struct.pack(
        "<3s8sHBHBHHBHHHIIIHHIHH12sBBBI11s8s", b"\xeb\x58\x90", b"MSWIN4.1", SECTOR, 1, RESERVED, 2, 0, 0, 0xF8, 0,
        63, 255, START, total, fat_sectors, 0, 0, root_at, 1, 6, b"", 0x80, 0, 0x29, 0x4D4F5255, b"MORUMORI   ",
        b"FAT32   ").ljust(510, b"\0") + b"\x55\xaa"
    info = (b"RRaA".ljust(484, b"\0") + b"rrAa" + struct.pack("<II", clusters - used, used + 2)).ljust(510, b"\0") + b"\x55\xaa"
    # Type 0xEF: the partition a firmware looks for its programs in.
    table = struct.pack("<B3sB3sII", 0x80, b"\xfe\xff\xff", 0xEF, b"\xfe\xff\xff", START, total)
    mbr = b"\0" * 440 + b"MoRu\0\0" + table.ljust(64, b"\0") + b"\x55\xaa"

    fat_bytes = struct.pack(f"<{len(fat)}I", *fat)
    with open(out, "wb") as f:
        def put(sector, content):
            f.seek(sector * SECTOR)
            f.write(content)

        put(0, mbr)
        for copy in (0, 6):
            put(START + copy, boot)
            put(START + copy + 1, info)
        put(START + RESERVED, fat_bytes)
        put(START + RESERVED + fat_sectors, fat_bytes)
        put(START + RESERVED + 2 * fat_sectors, b"".join(d.ljust(SECTOR, b"\0") for d in data))
        f.truncate((START + total) * SECTOR)
    print(f"{out}: {(START + total) * SECTOR / 1e6:.0f} MB")


main()
