#!/usr/bin/env python3
"""pack.py PROGRAM.PRX NETWORK EBOOT.PBP: the one file a PSP starts.

A PBP is eight parts one after the other, any of them empty: a table of facts
(PARAM.SFO), pictures and sound for the menu, the program, and data that the
system does not load. The network is that data.
"""
import struct
import sys


def facts(values):
    names, data, index = b"", b"", b""
    for name, value in sorted(values.items()):
        if isinstance(value, int):
            kind, raw = 0x0404, struct.pack("<I", value)
        else:
            kind, raw = 0x0204, value.encode() + b"\0"
        room = -(-len(raw) // 4) * 4
        index += struct.pack("<HHIII", len(names), kind, len(raw), room, len(data))
        names += name.encode() + b"\0"
        data += raw.ljust(room, b"\0")
    names = names.ljust(-(-len(names) // 4) * 4, b"\0")
    start = 20 + len(index)
    return struct.pack("<4sIIII", b"\0PSF", 0x101, start, start + len(names), len(values)) + index + names + data


def main():
    program, network, out = sys.argv[1:]
    sfo = facts({
        "BOOTABLE": 1, "CATEGORY": "MG", "DISC_ID": "MORU00001", "DISC_VERSION": "1.00", "MEMSIZE": 1,
        "PARENTAL_LEVEL": 1, "PSP_SYSTEM_VER": "6.60", "REGION": 0x8000, "TITLE": "MoruMori-1",
    })
    parts = [sfo, b"", b"", b"", b"", b"", open(program, "rb").read(), open(network, "rb").read()]
    at, table = 40, []
    for i, part in enumerate(parts):
        parts[i] = part.ljust(-(-len(part) // 16) * 16, b"\0") if i < 7 else part
        table.append(at)
        at += len(parts[i])
    with open(out, "wb") as f:
        f.write(struct.pack("<4sI8I", b"\0PBP", 0x10000, *table) + b"".join(parts))


main()
